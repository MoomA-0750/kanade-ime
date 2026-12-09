// TSF のテキストサービス本体。キーはエンジンに渡し、返ってきた命令（入力中の文字・確定・モード）を書くだけ
#pragma once
#include <windows.h>
#include <msctf.h>
#include <wrl/client.h>

#include <functional>
#include <memory>
#include <string>
#include <vector>

#include "EngineClient.h"
#include "LangBarButton.h"
#include "Popups.h"

namespace kanade {

using Microsoft::WRL::ComPtr;

class TextService : public ITfTextInputProcessorEx,
                    public ITfThreadMgrEventSink,
                    public ITfThreadFocusSink,
                    public ITfKeyEventSink,
                    public ITfCompositionSink,
                    public ITfCompartmentEventSink,
                    public ITfDisplayAttributeProvider {
public:
    TextService();
    ~TextService();

    // IUnknown
    STDMETHODIMP QueryInterface(REFIID riid, void** ppv) override;
    STDMETHODIMP_(ULONG) AddRef() override;
    STDMETHODIMP_(ULONG) Release() override;

    // ITfTextInputProcessor(Ex)
    STDMETHODIMP Activate(ITfThreadMgr* threadMgr, TfClientId clientId) override;
    STDMETHODIMP ActivateEx(ITfThreadMgr* threadMgr, TfClientId clientId, DWORD flags) override;
    STDMETHODIMP Deactivate() override;

    // ITfThreadMgrEventSink
    STDMETHODIMP OnInitDocumentMgr(ITfDocumentMgr*) override { return S_OK; }
    STDMETHODIMP OnUninitDocumentMgr(ITfDocumentMgr*) override { return S_OK; }
    STDMETHODIMP OnSetFocus(ITfDocumentMgr* focus, ITfDocumentMgr* prevFocus) override;
    STDMETHODIMP OnPushContext(ITfContext*) override { return S_OK; }
    STDMETHODIMP OnPopContext(ITfContext*) override { return S_OK; }

    // ITfThreadFocusSink（アプリをまたいだフォーカスの出入り）
    STDMETHODIMP OnSetThreadFocus() override;
    STDMETHODIMP OnKillThreadFocus() override;

    // ITfKeyEventSink
    STDMETHODIMP OnSetFocus(BOOL) override { return S_OK; }
    STDMETHODIMP OnTestKeyDown(ITfContext* context, WPARAM wParam, LPARAM lParam, BOOL* eaten) override;
    STDMETHODIMP OnTestKeyUp(ITfContext* context, WPARAM wParam, LPARAM lParam, BOOL* eaten) override;
    STDMETHODIMP OnKeyDown(ITfContext* context, WPARAM wParam, LPARAM lParam, BOOL* eaten) override;
    STDMETHODIMP OnKeyUp(ITfContext* context, WPARAM wParam, LPARAM lParam, BOOL* eaten) override;
    STDMETHODIMP OnPreservedKey(ITfContext*, REFGUID, BOOL* eaten) override {
        *eaten = FALSE;
        return S_OK;
    }

    // ITfCompositionSink
    STDMETHODIMP OnCompositionTerminated(TfEditCookie ec, ITfComposition* composition) override;

    // ITfCompartmentEventSink（言語バーなど、キー以外での日本語のオン/オフ）
    STDMETHODIMP OnChange(REFGUID guid) override;

    // ITfDisplayAttributeProvider
    STDMETHODIMP EnumDisplayAttributeInfo(IEnumTfDisplayAttributeInfo** ppEnum) override;
    STDMETHODIMP GetDisplayAttributeInfo(REFGUID guid, ITfDisplayAttributeInfo** ppInfo) override;

    // メッセージだけの窓（エンジンから自分から届いたものを UI のスレッドで受ける）
    void OnPushMessage();
    // アプリごとの打ち始めのため、前面のウィンドウのタイトルを title 行で知らせる。force でなければ変わったときだけ。
    // late はキーを押して初めて変化に気づいた印
    void SendTitle(bool force, bool late);
    // タイトルを見るタイマー（フォーカスのあるあいだだけ動かす）
    void WatchTitle();
    void OnTitleTimer();

private:
    bool Connect();
    // 入力の記録のため、入力欄の種類（InputScope。読めなければ secret）と exe 名を field 行で知らせる。
    // 編集セッションで読むので届くのは少し遅れる（その間エンジンは記録しない）。force でなければ、前回の送信から 1 秒以上あとで、変わったときだけ
    void SendField(ITfContext* context, bool force);
    std::vector<std::string> KeyFields(WPARAM wParam, LPARAM lParam, bool down);
    bool ProcessKey(ITfContext* context, const std::vector<std::string>& fields, bool down, Reply* reply);
    BOOL TestKey(ITfContext* context, WPARAM wParam, LPARAM lParam, bool down);
    struct KeyId {
        std::vector<std::string> fields;
        bool operator==(const KeyId&) const = default;
    };
    KeyId MakeKeyId(WPARAM wParam, LPARAM lParam, bool down);
    void DropPending(ITfContext* context);
    void EndCompositionLater();
    static bool IsTransitory(ITfContext* context);
    static void Resend(WPARAM wParam, LPARAM lParam);
    // 声のコマンドの送信・次の欄（Enter・Tab を押して離す）
    static void PressKey(WORD vk);
    void HandleKey(ITfContext* context, WPARAM wParam, LPARAM lParam, bool down, BOOL* eaten);
    void SendContext(ITfContext* context);
    std::wstring SelectedText(ITfContext* context);
    void UpdateSelectionRect(ITfContext* context);
    void UpdateRect(TfEditCookie ec, ITfContext* context, ITfRange* range);
    // 候補の窓・カーソルの近くの表示（cands・hidecands・indicator・hideindicator）
    void ApplyUi(const std::vector<Command>& ui);

public:
    // 編集セッションの中で受けた窓の命令を出す（メッセージだけの窓から呼ぶ）
    void FlushUi();

private:
    void ShowIndicator(const std::wstring& text, UINT durationMs);
    void HidePopups();
    HRESULT EditSync(ITfContext* context, DWORD flags, std::function<HRESULT(TfEditCookie)> fn);
    void ApplyCommands(ITfContext* context, std::vector<Command> commands, bool sync);
    void InitDisplayAttributes();

public:
    void SetMode(bool japanese);

private:

    // 書き込み（編集セッションの中で呼ぶ。Composition.cpp）
    void ApplyInSession(TfEditCookie ec, ITfContext* context, const std::vector<Command>& commands);
    HRESULT StartComposition(TfEditCookie ec, ITfContext* context);
    void SetComposingText(TfEditCookie ec, ITfContext* context, const std::wstring& text, int cursor, int focused,
                          const std::vector<int>& segments);
    void Commit(TfEditCookie ec, ITfContext* context, const std::wstring& text);
    void Replace(TfEditCookie ec, ITfContext* context, const std::wstring& expected, const std::wstring& typed,
                 const std::wstring& replacement);
    // 声のコマンドの「全部消して」「取り消して」（Composition.cpp）
    void VoiceEdit(TfEditCookie ec, ITfContext* context, const std::string& kind, const std::wstring& text);
    void EndComposition(TfEditCookie ec);
    void UpdateCaret(TfEditCookie ec, ITfContext* context);
    static void SetSelectionAt(TfEditCookie ec, ITfContext* context, ITfRange* range, TfAnchor anchor);

    // OnTestKeyDown で処理して、OnKeyDown で書くのを待っているキー
    struct PendingKey {
        bool valid = false;
        KeyId id;
        Reply reply;
    };
    PendingKey pending_;
    // 処理したキーの通し番号（エンジンから自分から届いた入力中の文字が古いかを見る）
    unsigned long long keySeq_ = 0;
    std::string fieldSent_;       // 最後に送った field 行の中身（空なら未送信。focus 1 のたびに空に戻す）
    ULONGLONG fieldTick_ = 0;     // 最後に field を読みに行った時刻（GetTickCount64）
    std::string titleSent_;       // 最後に送ったウィンドウのタイトル

    LONG refs_ = 1;
    ComPtr<ITfThreadMgr> threadMgr_;
    TfClientId clientId_ = TF_CLIENTID_NULL;
    DWORD threadMgrCookie_ = TF_INVALID_COOKIE;
    DWORD threadFocusCookie_ = TF_INVALID_COOKIE;
    DWORD compartmentCookie_ = TF_INVALID_COOKIE;
    ComPtr<ITfComposition> composition_;
    ComPtr<ITfContext> compositionContext_;
    std::unique_ptr<EngineClient> engine_;
    // タスクバーの入力の表示（「あ」「A」と右クリックのメニュー）
    LangBarButton* langBar_ = nullptr;
    // 候補の窓と、カーソルの近くの表示（このプロセスの中に出す）。最後に分かった入力中の文字（選んでいる文節）の位置
    std::unique_ptr<CandidateWindow> candidates_;
    std::unique_ptr<IndicatorWindow> indicator_;
    RECT caretRect_ = {100, 100, 100, 120};
    std::vector<Command> pendingUi_;
    HWND window_ = nullptr;
    bool japanese_ = false;
    bool settingCompartment_ = false;
    // 候補の窓を出す位置（選んでいる文節。変換中でなければ入力中の文字の先頭）
    LONG anchorOffset_ = 0;
    LONG anchorLength_ = 0;
    TfGuidAtom atomInput_ = TF_INVALID_GUIDATOM;
    TfGuidAtom atomFocused_ = TF_INVALID_GUIDATOM;
    TfGuidAtom atomConverted_ = TF_INVALID_GUIDATOM;
};

}  // namespace kanade
