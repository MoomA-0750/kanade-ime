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
                assertEquals(pair.first.log?.map { it.toString() }, pair.second.log?.map { it.toString() }, "${scene.id} step $i log")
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
            val steps = scene.steps.mapIndexed { i, s -> if (inputs[i] != null) s.copy(input = inputs[i], send = emptyList()) else s }
            val now = Golden.run(scene.withSteps(steps))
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
        var skipped = 0
        for (line in lines("engine")) {
            val (scene, recorded) = GoldenEngine.parse(line)
            // 本物の辞書の場面は辞書（KANADE_DICT_DIR）があるときだけ流す。飛ばした数は出す
            if (scene.dict.kind == "system" && (!GoldenSystem.available() || (scene.dict.reverse && !GoldenSystem.reconvAvailable()))) {
                skipped++
                continue
            }
            val now = GoldenEngine.run(scene)
            assertEquals(recorded.size, now.size, scene.id)
            for ((i, pair) in recorded.zip(now).withIndex()) {
                assertEquals(pair.first.cmds.map { it.toString() }, pair.second.cmds.map { GoldenEngine.cmdJson(it).toString() }, "${scene.id} step $i cmds")
                assertEquals(pair.first.consumed, pair.second.consumed, "${scene.id} step $i consumed")
                assertEquals(pair.first.ret?.value, pair.second.ret?.value, "${scene.id} step $i ret")
                assertEquals(pair.first.ret == null, pair.second.ret == null, "${scene.id} step $i ret の有無")
                assertEquals(pair.first.log?.map { it.toString() }, pair.second.log?.map { GoldenEngine.eventJson(it).toString() }, "${scene.id} step $i log")
            }
            scenes++
        }
        if (skipped > 0) println("engine 層: 本物の辞書の場面 $skipped を飛ばした（KANADE_DICT_DIR が無い）")
        assertTrue(scenes >= 319, "engine 層の場面が少ない: $scenes")
    }

    @Test
    fun recordingIsStable() {
        // 記録を作り直しても同じ行になる（スレッド・時刻に左右されない）
        val system = GoldenSystem.available()
        val again = GoldenSeeds.recordLines(GoldenSeeds.seeds()) + GoldenSeeds.recordLines(GoldenSeeds.fuzz()) + GoldenEngine.recordAll() +
            (if (system) GoldenEngine.recordScenes(GoldenSystem.scenes()) else emptyList()) +
            (if (GoldenSystem.reconvAvailable()) GoldenEngine.recordScenes(GoldenSystem.reconvScenes()) else emptyList())
        fun byId(ls: List<String>) = ls.map { JSONObject(it) }.associate { (it.getString("layer") + ":" + it.getString("id")) to it.toString() }
        val recorded = byId(allLines().filter { l -> JSONObject(l).getJSONObject("dict").let { d -> (system || d.getString("kind") != "system") && (GoldenSystem.reconvAvailable() || !d.optBoolean("reverse", false)) } })
        val now = byId(again)
        assertEquals(recorded.keys, now.keys)
        for ((id, json) in recorded) assertEquals(json, now[id], "記録が毎回同じにならない: $id")
    }
}
