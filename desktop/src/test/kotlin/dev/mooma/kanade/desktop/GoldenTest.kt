package dev.mooma.kanade.desktop

import org.json.JSONObject
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** 共通試験（docs/GOLDEN.md）。記録（testdata/golden）と今のエンジンの出力を比べる。記録が無ければ失敗（飛ばさない） */
class GoldenTest {
    private val dir = generateSequence(File("").absoluteFile) { it.parentFile }.map { File(it, "testdata/golden") }.first { it.isDirectory }

    private fun allLines(): List<String> = dir.listFiles { f -> f.name.endsWith(".jsonl") }!!.sortedBy { it.name }.flatMap { f -> f.readLines().filter { it.isNotBlank() } }

    private fun lines(layer: String): List<String> = allLines().filter { JSONObject(it).getString("layer") == layer }

    @Test
    fun replayRawSendMatchesRecording() {
        var scenes = 0
        for (line in lines("host")) {
            val (scene, recorded) = Golden.parse(line)
            val now = Golden.replay(scene)
            assertEquals(recorded.size, now.size, scene.id)
            for ((i, pair) in recorded.zip(now).withIndex()) {
                assertEquals(pair.first.out, pair.second.out, "${scene.id} step $i out")
                assertEquals(pair.first.req.map { it.toString() }, pair.second.req.map { it.toString() }, "${scene.id} step $i req")
            }
            scenes++
        }
        assertTrue(scenes >= 100, "場面が少ない: $scenes")
    }

    @Test
    fun inputsReproduceSendAndView() {
        for (line in lines("host")) {
            val (scene, recorded) = Golden.parse(line)
            val inputs = Golden.inputs(line)
            val steps = scene.steps.mapIndexed { i, s -> if (inputs[i] != null) Golden.Step(s.client, inputs[i], emptyList()) else s }
            val now = Golden.run(Golden.Scene(scene.id, scene.spec, scene.note, scene.dict, scene.settings, scene.keyStyle, scene.startMode, scene.toggles, scene.snippets, steps))
            for ((i, pair) in recorded.zip(now).withIndex()) {
                assertEquals(pair.first.send, pair.second.send, "${scene.id} step $i send")
                assertEquals(pair.first.view?.toString(), pair.second.view?.toString(), "${scene.id} step $i view")
            }
        }
    }

    /** engine 層: EngineHost を通さず、素の InputEngine に op を流して記録と比べる（EngineHost の記録の口の漏れもここで落ちる） */
    @Test
    fun engineLayerReplaysOnBareEngine() {
        var scenes = 0
        for (line in lines("engine")) {
            val (scene, recorded) = GoldenEngine.parse(line)
            val now = GoldenEngine.run(scene)
            assertEquals(recorded.size, now.size, scene.id)
            for ((i, pair) in recorded.zip(now).withIndex()) {
                assertEquals(pair.first.first.map { it.toString() }, pair.second.cmds.map { GoldenEngine.cmdJson(it).toString() }, "${scene.id} step $i cmds")
                assertEquals(pair.first.second, pair.second.consumed, "${scene.id} step $i consumed")
            }
            scenes++
        }
        assertTrue(scenes >= 240, "engine 層の場面が少ない: $scenes")
    }

    @Test
    fun recordingIsStable() {
        // 記録を作り直しても同じ行になる（スレッド・時刻に左右されない）
        val again = GoldenSeeds.recordLines(GoldenSeeds.seeds()) + GoldenSeeds.recordLines(GoldenSeeds.fuzz()) + GoldenEngine.recordAll()
        fun byId(ls: List<String>) = ls.map { JSONObject(it) }.associate { (it.getString("layer") + ":" + it.getString("id")) to it.toString() }
        val recorded = byId(allLines())
        val now = byId(again)
        assertEquals(recorded.keys, now.keys)
        for ((id, json) in recorded) assertEquals(json, now[id], "記録が毎回同じにならない: $id")
    }
}
