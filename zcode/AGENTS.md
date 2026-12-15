# zcode

VS Code 風のコードエディタ（APPLaunch アプリ）。**Rust** で書く。段階 6（ショートカット一覧・
控え・.deb）まで実装済み（`docs/design.md` §11）。

## 文書

| ファイル | 中身 |
|---|---|
| `docs/design.md` | 設計・crate 構成・スレッド構成・遅延の目標・ハイライトの拡張方式・SD 前提のデータの持ち方・LSP の方針・段階とモデルの担当。**実装担当は自分の節と「共通の約束」（§3）を先に読む** |
| `docs/measurements.md` | 設計の根拠になる実測値（測り方・条件・出典つき）。数字を変えるときはここを先に直す |
| `docs/stage1-notes.md` | 段階 1 の作業メモ: API の決定と理由、design.md への提案、実機の計測、未解決の点、**キー確認の進め方** |
| `docs/ui-mock.html` | 画面のモック（320×170 実寸を拡大表示）。画面 1〜11 とショートカットの全項目 |
| `docs/setup-remote-build.md` | **人向け**の導入手順: Cloudflare（プラン・Zero Trust・サービストークン・Access・deploy・秘密の値）、Tailscale と PC（ACL・ファイアウォール）、実機ごとの設定、トークンを失くしたとき |
| `docs/remote-build.html` | 外でビルド・試験・型検査する仕組みの設計（Cloudflare Containers / PC、認証、送る形・返す形、実機側の別プロセス `zc-remote`）。却下した案の理由つき。未実装。ユーザーの決定（2026-11-16）: Cloudflare が前提、`zc-remote` の TLS の暗号は ring（「pure Rust だけ」の例外。zcode 本体には入れない）、最後に成功した実行ファイルをプロジェクトごとに 1 つ SD（`~/.cache/zcode/bin/`）に残す（「再計算できるキャッシュは SD に書かない」の例外。オフラインでは作り直せないため） |
| `docs/stage3-design.md` | 段階 3 の残りの設計: 外部ビルド（受付 `zc-buildd`・実機側 `zc-remote`・Cloudflare の Worker / DO / コンテナ・約束）、zcode へのつなぎ込み、診断の持ち方、JS / TS の F5、人がやる準備、**課題の表（持ち物・順番・担当）**。課題は C4（スナップショット。最初の deploy の後）以外実装済み（2026-11-17）。`remote-build.html` と食い違うところはこちらが優先 |
| `docs/lsp-design.md` | 型の情報（LSP）: rust-analyzer をビルド係で動かし、zcode は外部ビルドの道に乗る薄い相手（約束・各層の決めごと・試験・未確認） |
| `bench/` | 実測に使ったベンチマーク（`bench/README.md`）。測り直すときはこれを使う |

## 守ること（設計の要点）

- **メインスレッドで待たない**: `fsync(fb0)` は flush スレッド、フォントと SKK 辞書の
  mmap に触るのは assist スレッド、SD への書き込みは storage スレッド。
  描画処理そのもの（文字合成・行差分）は並列化しない（全画面でも 0.7ms で、
  並列化しても縮まない）
- **液晶**: 書いたら fsync（しないと最大 56ms 待つ）。転送は 1 つの行範囲に丸められ、
  開始までの待ちも行数に比例するので、離れた変更は範囲ごとに分けて送る。
  続けて fsync すると最大 7ms 止まる（だから flush スレッドで呼ぶ）
- **ハイライト**: syntect は使わない（1 行 1.8ms・初回 200ms 停止・+11MB）。独自の
  規則（テキスト）をビルド時に DFA に変換して埋め込む（1 行 0.004ms）。言語の追加は
  `languages/<言語>/` に `language.toml`（設定と規則）と見本を置くだけ。規則には
  後方参照・先読み・Unicode 文字クラスを使わない
- **SD**: キャッシュを SD に書かない。控えは RAM（tmpfs）と SD の 2 段。保存は
  一時ファイル → fsync → rename
- **LSP**: 実機で常駐させない（jedi で初回 9〜11 秒・60MB）。最初の版は単語補完・保存時の
  構文チェック（`ast.parse`、約 0.4 秒）・アウトライン。Rust の型の情報は rust-analyzer を
  **ビルド係で**動かす（`docs/lsp-design.md`）
- 担当（Fable / Opus / Sonnet）は API（`zc-core` の型と各 crate の公開関数）を
  勝手に変えない。変えたいときは統合側（メインのセッション）に戻す

## 決めたこと（2026-11-16）

- 用途: 実機でコードを書いて、そのまま実行する
- 最初の版の機能: シンタックスハイライト、ファイルツリー、SKK 日本語入力、
  Markdown ライブプレビュー、ショートカット一覧、統合ターミナル／F5 実行、
  単語補完・保存時の構文チェック・アウトライン。クイックオープン・LSP は後の版
- 描画は fb0 へ直接（Python の zero_ui は使わず、Rust で同等のものを持つ）。
  配色は VS Code の Dark+、等幅フォントは実機の DejaVu Sans Mono
  （日本語は Noto Sans Mono CJK にフォールバック）
- エディタの文字は DejaVu Sans Mono 10px・行の高さ 12px（ユーザーが実機で決定。`zc-ui` の
  `CODE_PX` / `CODE_LINE_H`）。**2026-11-18 に同梱のフォントへ変えた**（下の「コードのフォント」）
- 作業フォルダの既定は `~/code`。終了は Ctrl+Q（Esc は終了に使わない）
- 日本語入力: **SKK を zcode に組み込む**。uim-skk は GTK / Qt / uim-fep 経由でしか
  効かず fb0 アプリに届かないため。辞書は実機の `/usr/share/skk/SKK-JISYO.L` と
  個人辞書 `~/.skk-uim-jisyo`（どちらも EUC-JP）をそのまま読み書きし、uim-skk と
  学習を共有する。システム辞書は全部読み込まず mmap + 二分探索（okuri-ari は降順、
  okuri-nasi は昇順で並んでいる）。入力モードはステータスバー右端（緑「かな」/
  黄「カナ」/「A」）、起動時は英数。▽ 読み入力 → Space で ▼ と候補一覧
  （asdfjkl で選択）→ 候補が無ければステータスバー上の登録欄で辞書登録。
  ターミナルパネルにも確定文字を送る
- Markdown（モック 10・11）: .md はライブプレビューで開き、装飾を付けたまま編集する。
  記号はカーソル行だけ薄く見せる。Ctrl+Shift+V でソース表示に切替。本文は
  プロポーショナル（Noto Sans CJK）、コードは等幅なので、描画は **行ごとに高さと
  字幅が変わる**前提で作る。CJK には斜体の字形が無いので、斜体は字形を傾けて合成する
- **よく使う操作は 2 つ押しまでで済ませる**（2026-11-17 ユーザーの方針）。Sym の記号（` / など）や
  Fn の矢印・F キーは、それだけで 2 つ押しになることに注意する。Ctrl+Shift+`（Ctrl・Shift・Sym・W の
  4 つ押し）は実機で押せなかったので、ターミナルの開閉は F12（Fn+P）、全画面は F11（Fn+O）にした
- ショートカット一覧画面: F1（Fn+1）で開く。文字入力で絞り込み、↑↓ で選んで Enter で
  その操作を実行（コマンドパレットを兼ねる）。一覧と実際のキー割り当ては
  **同じ 1 つの表** から作る

## 作り方・試し方

ワークスペースは `zcode/Cargo.toml`（`crates/*`。`bench/` は別）。Windows では開発
コンテナで回す（`cd zcode` してから）:

```powershell
..\container\dev.ps1 cargo test --workspace       # 単体テストと render-test
..\container\dev.ps1 ./build.sh                   # 実機用 (aarch64) → out/zcode
..\container\dev.ps1 cargo run -p zcode -- --fonttest --page 2 --render-test out/x.png
```

- render-test の正解画像は `tests/golden/`。描画を変えたら
  `ZCODE_UPDATE_GOLDEN=1 cargo test -p zcode --test render` で更新し、**画像を目で
  見てから**コミットする。不一致のときは隣に `*.actual.png` が出る（git 管理外）。
  実機で描いた PNG は開発コンテナの正解と 1 バイトも違わない（2026-11-16 確認）ので、
  描画の確認はコンテナだけで足りる
- 段階 1 で動く画面: `--keytest [--guide]`（キー確認）、`--fonttest`（フォント比較）、
  `--bench <line|line-status|scroll|full>`（描画の計測）。どれも `--stats` で終了時に
  計測値（起動の内訳、フレームの所要、fsync、RSS）を標準エラーに出す。`--help` 参照
- crate を足すときは `crates/<名前>/` に置けば入る。ほかの crate とやり取りする型は
  `zc-core` に置く（横同士は依存しない）

## 実機で動かすときの決まり

- 実機には `/tmp` にだけ置き、終わったら消す。**必ず `timeout` を付ける**
  （例: `timeout -s INT -k 5 30 /tmp/zcode --fonttest --auto 3000 --stats`）。zcode は
  キーボードを独占（`EVIOCGRAB`）し、液晶を上書きするので、固まると実機を操作できなくなる
- zcode は、ふつうの終了・SIGINT / SIGTERM / SIGHUP・panic・メインが固まった場合の
  どれでも、独占を放して起動前の画面に戻す（`crates/zcode/src/crash.rs`。実機で確認済み）。
  新しい終了経路を足したら、`--bench panic` / `--bench hang` と同じやり方で確かめる
- キー確認モードの終了は Esc を続けて 5 回（無操作 120 秒でも終わる）

## 段階 1 で分かったこと（2026-11-16、詳しくは `docs/stage1-notes.md`）

- 打鍵 1 回ぶんのこちらの持ち時間（`poll()` から戻る → 描画 → 行差分 → flush スレッドが
  `fsync` を呼ぶまで）は p50 0.2ms / p95 0.35ms。スクロールは 0.5 / 0.8ms。fsync →
  転送開始の 4.6ms（measurements.md）が支配的
- テキスト 1 行（11 画素行）を変えると、SPI には約 12.9KB（3 ページ ≒ 19 行ぶん）出る
- 起動 → 最初のフレームは 10〜12ms、RSS は約 6MB、スレッドは 3 本
- **APPLaunch は、ランチャー表示中は右上の時計と電池（行 2〜18）を描き続ける。** SSH から
  起動した zcode の画面は、そこだけ上書きされる（SPI は 17.9kB/秒のまま）。APPLaunch から
  アプリとして起動したときに止まるかは未確認
- `/dev/input/event*` を全部開いて名前を調べると 60〜85ms かかる。キーボードは sysfs
  （`/sys/class/input/event*/device/name`）で探して、目当てのものだけ開く
- 初めての字が多い画面で、字形を 1 字ずつ最大 2ms 待つと 1 フレームが 145ms になった。
  1 フレームの合計にも上限（6ms）を入れてある（`zc_font::FRAME_WAIT_FACTOR`）
- **実機の実行ファイルに `toml` を入れない。** fat LTO の aarch64 ビルドで `toml` 0.8 の
  パーサが異常終了した（原因は未特定。x86_64・thin LTO・LTO なしでは起きない）。
  キー配列は `zc-input/build.rs` がビルド時に Rust の表に変換する。ユーザーの設定を
  実行時に TOML で読む段階になったら、先にこれを片づける
- キーボードのデバイスツリーの表は `keymap/cardputer-zero.toml` に写してある（キーコードと
  行列の位置）。イベントには MSC_SCAN（行列の位置）も付く。Sym レイヤーの記号は
  ランチャーと同じ表で確定済み（実行時はドライバの付属ファイルで上書き。
  `zc_input::Keymap::load_driver_map`）。キーを 1 つずつ押してもらう手順は要らなくなった

## 段階 2 で分かったこと（ハイライトと書き込み層、2026-11-16）

- 言語の足し方・`language.toml` の形・正規表現の制限は `languages/README.md`。規則の確認は
  `cargo run -p zcode-langc -- check|show`、`.sublime-syntax` の取り込みは `... -- import`
- **キーワードは `[words]` に書く**（正規表現の選択で書くと DFA が数百 KB になる）。
  文脈の最後の `include` は DFA を共有する。1 言語 100KB を超えるとビルドが警告し、
  `cargo test` が落ちる
- 見本の正解は `tests/golden/highlight/<言語>.txt`。言語のフォルダを足すと自動でテストされる
- 書き込みは `zc-store`（原子的な保存、CRC 付きの独自形式と `.bak`、2 段の控え、SKK 個人辞書の
  書き戻し）。storage ワーカーには `zc_store::submit` で依頼する

## 段階 2 の統合で決めたこと（2026-11-16）

- 保存は `zc-store` 経由（`save.rs` の `StoreSaver`）。内容が前回と同じでディスクも
  変わっていなければ書かない（「変更なし」）。開いた後にほかのプログラムが変えた
  ファイルを上書きしたら、ステータスバーで知らせる
- 保存できたら、`language.toml` の `check` を **`check` ワーカー**で使い捨てで走らせる（`intel.rs`。段階 3 で batch から移した）。
  `remote` のある言語はまずビルド係で check し、届かなければ手元の `check` に戻す。
  エラーは赤い波線・赤いタブ名・ステータスバーの件数 `⊗ n` と右のメッセージ（モック 13）。
  波線は編集に合わせて行をずらす
- 単語補完（モック 12）: 単語を 2 文字打つと自動で出す。Tab で確定（↑↓ で選ぶ、Esc で
  閉じる）。Enter は改行のまま。文字列・コメントの中、単語の途中では自動で出さない
  （Ctrl+Space なら出す）。確定は `TextDoc::replace_range` で 1 回の取り消しで戻せる
- アウトライン（モック 14）: Ctrl+O。`language.toml` の `[outline]` から作る。絞り込みで
  一致した項目の親は薄く残す（選べない）
- 小窓（補完）を閉じる・動かすときは、下にあった行だけ描き直す
  （`EditorView::invalidate_rows`）。全部を描き直すと SPI の転送が全画面ぶんになる
- エディタの試験は `SimpleDoc` と本物の `zc_buffer::Buffer` の両方で回す（`both!`）。
  一時フォルダは試験ごとに別にする（同じ名前だと並列に走ったときに消し合う）
- Shell / C の `check`・`run`、Rust の `run` の書き方は実機で未確認（`bash -n` / `gcc` の
  出力の形、実機に gcc・rustc があるか）

## TypeScript / JavaScript の方針（ユーザーが 2026-11-16 に決定）

- 言語は `languages/javascript/`（js / mjs / cjs）と `languages/typescript/`（ts / mts / cts）。
  JSX / TSX はタグの対応が書けないので対象外（限界は各 `language.toml` の先頭）
- 型チェックは**公式の TypeScript 7（Go 版。npm `@typescript/typescript-linux-arm64`）の
  `tsc`** を使う。tsc-rs は実機で 1.3〜2.2 倍速く軽かったが、`ulimit -v` が要る・終了コードが
  違う・作者が読んでいない AI 移植、という理由で採らない（サプライチェーンの信頼と継続的な
  更新を優先）。`tsc` が無い間は「構文チェックできない」と出る。実機にはまだ入れていない
- 型チェックは必須。TS の F5 は `tsc` で型チェックして JS を出力し、それを実行する
  （型を剥がすだけの esbuild は型チェックしないので使わない）。`run` は未設定（F5 の設計は後）
- JS の実行系は Cortex-A53 向けにビルドした LLRT（`runtimes/llrt/`）
- `--lib es2022,dom` は実機の Go 版 tsc で約 3.8 秒・約 91MB（実測）。LLRT のグローバルだけの
  小さな ambient `.d.ts` にすれば減らせる。ランタイムを入れるときに見直す

## 段階 3 の zc-term で分かったこと（2026-11-17）

- 使い方（fd の poll・`closed` で poll から外す・`try_wait`・`take_events`・画面の約束）は
  `crates/zc-term/src/lib.rs` の先頭。試験は本物の pty で回る（`cargo test -p zc-term`）
- **F5 の包み方**: `bash -c 'trap : INT; <cmd>; printf "\e]777;zcode-exit;%d\a" $?; exec bash -i'`。
  `trap : INT` が無いと Ctrl+C で外側の bash も死に、終了コードもシェルも残らない
  （`trap '' INT` は無視が子に引き継がれて Ctrl+C が効かなくなるので不可）
- **`send_text` は貼り付けの扱い**: bash 5.2 / Python 3.13 の REPL は括弧付き貼り付けを
  有効にするので、改行入りの文字列は囲まれて「実行されない」（貼り付けの安全策どおり）。
  コマンドを実行させたいときは `send_text(cmd)` のあと `send_key(Enter)`
- ロケールが空（C）だと readline が UTF-8 の字幅を数え違えて日本語の行の折り返しが崩れる。
  子に `LANG` / `LC_CTYPE` / `LC_ALL` が無ければ `LC_CTYPE=C.UTF-8` を足す（APPLaunch から
  起動した zcode の環境にロケールがあるかは未確認）
- zcode は SIGPIPE を無視している。子では全シグナルを既定に戻し、マスクも空にしてから exec
  する（しないと `yes | head` が終わらない）
- 解析の速さは実機で 8.6〜12MB/s（`docs/measurements.md` §10）。2ms の予算で 16KB 前後

## 段階 3 の組み込みで決めたこと（2026-11-17、モック 3・4）

- パネル（`zc-ui` の `TerminalPanel`）は下に 6 行、F11（Fn+O）で全画面（Ctrl+Shift+` は Sym も要る 4 つ押しで、実機で押せなかった）。中身が変わった行だけ
  描く（端末の dirty の印には頼らず、前回描いた行と比べる）。全角の右半分の空白は飛ばす
- キー: F12（Fn+P）は開閉（2026-11-18 から、下の「区画のあいだの移り方」）。端末にいる間は、区画のキー・
  F5 / Ctrl+Q 以外は全部端末へ送る
  （Ctrl+C も）。PgUp / PgDn（Fn+L / Fn+M。2026-11-18 に Shift+ の 3 つ押しから変えた）でスクロールバック。
  代替画面（less・vim など）の表示中は PgUp / PgDn をそのプログラムへ送る
- F5: 未保存なら保存が終わってから（`Saved` を待つ）、言語の `run` を新しい端末で実行する。
  作業フォルダはファイルのフォルダ、`{file}` はファイル名。前の端末は閉じる。`run` の無い
  言語は知らせるだけ。実行中はステータスバーが橙、終わったら終了コード（0 は緑、それ以外は赤）。
  終了コードは独自の OSC（`TermEvent::CommandExit`）で受け取り、そのままシェルになる
- イベントループは `Screen::poll_fd` の fd も待つ。打鍵を処理してから端末を読み、読み残しが
  あれば次の `poll()` を待たない。シェルが終わったら端末を捨てる（fd が poll から外れる）
- 正解画像はモック 3（実行中）だけ。モック 4（エラー終了）はシェルのプロンプトが環境で変わる
  ので、`cargo test -p zcode --test terminal -- --ignored` で `out/terminal-error.png` に描いて
  目で見る

## 段階 3 の残りの設計で決めたこと（2026-11-17、`docs/stage3-design.md`）

- 外部ビルドは **別のワークスペース `remote/`**（`zc-wire`・`zc-remote`・`zc-buildd`、Worker、
  イメージ）。ring・rustls・serde_json を zcode 本体の `Cargo.lock` に入れないため。回し方は
  `cd zcode\remote; ..\..\container\dev.ps1 cargo test --locked --workspace` と `./build.sh`
  （`out/zc-remote` = 実機用、`out/zc-buildd` = ビルド係用）
- zcode 本体に足したのは、診断の型（`zc_core::diag`。`zc-intel` からも同じ名前）、診断の置き場
  （`zc_intel::DiagStore`・`ShiftLog`）、UNIX ソケットの約束（`zc-remote-ipc`）、専用スレッドの
  口（`zcode/src/remote.rs`）、`AppEvent::Remote`、`check` ワーカー、`language.toml` の `remote`。
  2026-11-17 時点で C4 以外の課題（W1・W2・B1〜B4・D1〜D5・I1・Z1〜Z3・C1〜C3・H1・R1・M1）は実装済み・統合済み
  （`zcode-stage3-remote`）。zcode 側は `DiagStore`（ソースごとの置き換え・遅れた結果のずらし）、
  保存時のビルド係の check、F6（Fn+6）の「試験を実行」（モック 15）、起動時に `~/.local/bin` を PATH の先頭へ
- **雛形の公開の形（型・関数の名前と引数）は、課題の担当が勝手に変えない。** 課題は
  `docs/stage3-design.md` §13 の表のとおりに分け、課題どうしで同じファイルに触らない
- F5（Rust / C）は、ターミナルで `zc-remote run <file>` を動かす形にする（zcode の F5 の
  仕組みは変えない）。保存時の check と「試験を実行」は専用スレッド経由
- ring は開発コンテナのクロスの gcc だけで aarch64 にビルドできた（LSE / RCpc の命令は 12 個）

## ビルド係のイメージ・deploy・CI（課題 C3、2026-11-17）

- イメージ `remote/container/Dockerfile`（文脈は zcode/、`zcode/.dockerignore` で絞る）。版は ARG で固定:
  ベース `debian:trixie-20261104-slim@sha256:…`、rustup 1.29.3（rustup-init の SHA-256）、Rust 1.100.0、
  Node 26.13.1（SHASUMS256 の値）、esbuild 0.28.2・TypeScript 7.0.2（`remote/container/tools/package-lock.json`
  の integrity、`npm ci --ignore-scripts`）。git・Python・フォントは入れない。実行は uid 1000 の builder。
  `CARGO_HOME` と `npm_config_cache` は置き場（`/var/lib/zc-buildd`）の中（PC ではボリュームに残る）
- 大きさ: 展開後 1.52GB、送る形（gzip の層の合計）約 500MB（Rust 263・apt 140・Node 52・ベース 29・
  tsc / esbuild 15・受付 0.4MB）。`/opt/rustup` が 762MB で大半。LSP で rust-analyzer と rust-src を足して 1.63GB（gzip で約 25MB 増）
- 版を上げるとき: ARG の値（と `tools/` の lock）を書き換え → `run-pc.ps1 -Build` → 中で試験:
  `wslc run --rm -v "<zcode>:/work:ro" -w /work/remote -e CARGO_TARGET_DIR=/var/lib/zc-buildd/t --entrypoint bash cz-builder:latest -c "cargo test --locked -p zc-buildd"`。
  `bash tools/test-install-runtimes.sh` もイメージの中で通る（60 件）
- イメージの中では zc-buildd の試験が 1 つも飛ばない（zstd・node・tsc・esbuild がある）。TypeScript 7 の tsc は
  `return /* 日本 */ "2";` の型の誤りを `return` の位置に出すので、Node の試験は誤りを CJK の後ろの引数に置く形に
  直した（2026-11-17）。`tests/jobs.rs` の、殺した直後のプロセスグループ（zombie）とフォルダの消え方を
  すぐに見る 3 つの試験も、消えるまで待つ形に直した（60 回続けて通る）
- Worker の依存は `remote/worker/package-lock.json`（wrangler 4.163.0・vitest 3.2.7・TypeScript 7.0.2・
  workers-types 5.20261116.1）。`.npmrc` で `ignore-scripts=true`（esbuild・workerd は OS ごとの
  optionalDependencies で動く）。試験は Node の上（`vitest.config.ts`、`node:sqlite` で Node 22.13 以上）。
  `@cloudflare/vitest-pool-workers` は使っていない
- `wrangler.jsonc` の項目名は wrangler 4.163.0 の `config-schema.json` と公式の文書で確かめた
  （`containers[].scheduling_policy: "durable_object"`・`images.<名前>.{dockerfile,build_context}`。
  この方式では `instance_type`・`max_instances` は書けず、大きさは DO が `start({instance})` で渡す →
  `vars.INSTANCE_TYPE`）。DO は `migrations` ではなく `exports`（公式の例の形。両方は書けない）。
  実物での deploy は未確認
- `wrangler deploy --dry-run` は、Dockerfile のイメージがあると **dry-run でも docker を呼ぶ**。
  `--containers-rollout=none` を付けるとイメージを飛ばす（CI はこれで設定と束ね方だけ確かめる）
- **deploy は Windows から `remote\container\deploy.ps1`（docker なし）**。wrangler の呼ぶ docker を
  `wrangler-docker/docker-shim.mjs` が wslc に読み替える。Windows の Node は `.cmd` / `.ps1` を shell なしで
  起動できない（EINVAL）ので、`WRANGLER_DOCKER_BIN` には `.mjs` のパスを入れ、`NODE_OPTIONS=--require
  spawn-hook.cjs` がその起動だけを `node docker-shim.mjs` に差し替える。wrangler 4.163.0 が deploy で呼ぶ
  docker: `info`・`build --load -t T --platform linux/amd64 --provenance=false -f - <文脈>`（Dockerfile は
  標準入力）・`image inspect T --format <Go の書式>`・`login --password-stdin`・`tag`・`push`・
  `manifest inspect -v`・`image rm`。確かめたこと: `deploy.ps1 -DryRun` が通る（wslc でイメージを作り、
  後で消す）、ローカルのレジストリ（`registry:3.0.0`）への tag・login・push・RepoDigests・manifest の読み替え。
  未確認: `registry.cloudflare.com` への login・push（最初の本番の deploy で）
- wslc（3.0.5）で分かったこと: `-p 7411:7411` は **127.0.0.1 だけ**で待つ（docker と違う）。
  `-p <アドレス>:7411:7411` はそのアドレスだけ。Windows 側で待つのは `dllhost.exe`。名前付きボリュームは
  初回にイメージの中身と持ち主で作られる。`.dockerignore` と `build -f -` は効く。`build` に
  `--platform`・`--load`・`--provenance` は無い。`image inspect --format` は json だけ（Go の書式は無い）。
  `manifest` コマンドは無い。push のあと RepoDigests は埋まる。`localhost:<公開したポート>` のレジストリへ
  push できる
- `run-pc.ps1`: Tailscale のインターフェースの IPv4 だけに公開（無ければ止まる）、`-Bind 127.0.0.1` で手元だけ、
  `-Detach` / `-Stop`。実機（tailnet の別の機体）から届くかは、ACL とファイアウォールを入れてから確かめる
- CI: `zcode-remote`（開発コンテナで remote の `cargo test`・`build.sh` の aarch64 と LSE の数・
  `test-install-runtimes.sh`）、`zcode-worker`（tsc・vitest・`wrangler deploy --dry-run --containers-rollout=none`）、
  `zcode-builder`（イメージを作って中で `cargo test -p zc-buildd` と `/healthz`。イメージか受付が変わったときだけ。
  層は GitHub Actions のキャッシュ scope=cz-builder）。zcode 本体の `zcode` ジョブは `zcode/remote/` だけの変更では回らない

## 段階 4 の zc-skk で分かったこと（2026-11-17）

- 使い方（打鍵 → `lookup` を assist で引く → `candidates_ready`、`take_changes` を zc-store の
  `DictChange::Learn` に、フォーカスが移ったら `reset`）とキーの表・本物の SKK との違いは
  `crates/zc-skk/src/lib.rs` の先頭。試験は辞書を EUC-JP で作って回る（`cargo test -p zc-skk`）
- **探索の結果を渡すまで、続く打鍵はエディタが取っておく**（「Space の直後の a」を正しく扱う
  ため）。取っておかなくても Skk が取っておくが、その打鍵で確定した文字列は次の打鍵まで遅れる
- ▼ では `asdfjkl` と `x` が候補の操作なので、`k` などは確定しない（SKK と同じ）。続けて
  打つなら Enter で確定する
- 実機の SKK-JISYO.L: 冷えた状態の `open` 約 19ms・1 回目の探索約 35ms、温まれば 1 回 0.01ms。
  全 175,786 項目が二分探索で見つかる（並びの前提は正しい）。`docs/measurements.md` §11

## 段階 4 の組み込みで決めたこと（2026-11-17、モック 7〜9）

- エディタとターミナルの打鍵は、まず `zc_skk::Skk` を通す（ツリー・入力欄・アウトラインでは通さない）。
  確定した文字は文書（ターミナルなら `send_text`）へ入れ、SKK が使わなかった打鍵はふつうに処理する。
  英数モードで SKK が使うのは Ctrl+J だけ
- 辞書引きは assist スレッド。システム辞書は最初に引くとき（またはかなモードに入ったとき、先読み
  つきで）開く。結果を待つ間の打鍵は取っておき、結果の後に流す（「Space の直後の a」）。
  試験では `ZCODE_SKK_DICT` で小さな辞書を指す
- 学習した語は 5 分ためて（`TimerId::SkkFlush`）と Ctrl+Q での終了時に、zc-store の
  `SkkSync`（uim-skk と同じロック → 読み直し → 重ねて書く）で書く。SD に毎回書かないため。
  **Esc の長押し（ランチャーの強制終了）や電源断では、ためていた分は書かれない**
- 個人辞書 `~/.skk-uim-jisyo` は起動時にメインで読む（数 KB）。2 号機には無い（最初の学習で作られる）
- 表示: 本文の未確定は `EditorView::set_preedit`（▽ は下線、▼ は青地、送り仮名は `*` の後ろに薄く）。
  候補一覧は ▼ の語の下（下に入らなければ上）、登録欄はステータスバーの上に 1 行で、その分エディタ・
  ツリー・ターミナルを縮める。登録中は本文に ▼ 読みを残す。ターミナルでの未確定はステータスバーの左に出す
- 正解画像: `skk-reading.png` / `skk-converting.png` / `skk-registration.png`（`cargo test -p zcode --test skk`）

## 段階 5 の組み込みで決めたこと（2026-11-17、モック 10・11）

- .md（言語名が Markdown）はライブプレビュー（`zc_ui::MdLayouter`）で開く。解析結果
  `zc_markdown::MdDocument` はタブ（`MdState`）とレイアウトで `Rc<RefCell<_>>` を共有する
- 編集のたびに `MdDocument::edited` で編集したブロックだけ直し、プレビュー中なら
  `EditorView::recheck_all`（見えている行を組み直し、変わった行だけ描く）。`edited` が `true`
  （境目が変わったかもしれない）なら全体を解析し直す: `MD_MAIN_PARSE_LINES` 行まではメインで、
  超えたら batch（版つき。古い結果は捨てて頼み直す）
- Ctrl+Shift+V でプレビュー ⇔ ソース（`set_layouter`。同じバッファ・同じカーソル）。ソース表示は
  コードと同じ等幅で、ハイライトは `languages/markdown`。ステータスバーの左に「プレビュー」/「ソース」
- Ctrl+Enter でカーソル行のチェックボックスを切り替え（1 回の取り消しで戻る）。Alt+B / Alt+I で
  選択を `**` / `*` で囲む（選択が無ければ記号の組を入れて間にカーソル）
- 正解画像: `md-preview.png` / `md-source.png`（`cargo test -p zcode --test markdown`）
- 実機の解析: 1 行約 4.5µs（`docs/measurements.md` §12）。`MD_MAIN_PARSE_LINES` = 400
- 見た目でモックから変えたところ（`zc-ui` の `mdlayout.rs`）: コードと記号は等幅 9px（DejaVu Sans Mono は
  8px 以下で `z` の斜線が消えて `=` に見える。8px 以下の等幅を使うところは同じ問題に注意）。カーソルの無い
  空の行は 6px、``` の行は 2px につぶす。引用は自分の行に `>` がある行だけ線を引く（CommonMark の
  遅延継続は引用として描かない）。番号付きリストの番号は青で残す
- `zc-markdown` の `edited` はブロック単位で解析し直し、`false` のときは全体の解析と同じ結果になる
  （ランダムな編集の試験で確かめている）。`]:`（参照リンクの定義）がある文書は毎回 `true`
- レイアウトは解析結果を `try_borrow` で読む。`MdDocument` を `borrow_mut` したまま描画しない

## 段階 6 で決めたこと（2026-11-17、モック 5・6、§8.4）

- F1（Fn+1）でショートカット一覧（`zc_ui::ShortcutList`）。行は `commands::BINDINGS` から作る（キー割り当てと
  同じ表）。文字で絞り込み（操作名の部分一致、または「ctrl s」のようなキー名）、↑↓ で選び Enter で実行、
  Esc / F1 で閉じる。開いている間はタブバーに「ショートカット」のタブを足す。Fn レイヤーの物理キー
  （Fn+5 など）は `zc-ui` の `shortcuts::fn_physical`（矢印・Home/End などの位置は実機で未確認）
- 控え: 操作が 2 秒止まったら段 1（RAM）、60 秒止まったか Ctrl+Tab でタブを切り替えたら段 2（SD）を
  storage スレッドで書く（`BackupPolicy`、`TimerId::Backup`）。未保存の文書が無くなったら控えを消す。
  Ctrl+Q での終了は控えを消し、シグナル（ランチャーの Esc 長押しなど）での終了は `Screen::stop` で
  未保存の内容を両方の段にその場で書く
- 起動時: storage スレッドで控えを読み（`Saver::restore_job`）、ディスクと違う未保存の内容があれば
  ステータスバー（橙）で「Enter 戻す / Esc 捨てる」と尋ねる。答えるまでほかのキーは効かず、控えも
  上書きしない。戻した内容は「ディスクの中身を 1 回の編集で置き換えた」形（未保存の印が付き、1 回の
  取り消しでディスクの中身に戻る）。読み込み中のタブには読み終わってから入れる
- .deb: `./build.sh <版>` で `zcode_<版>_arm64.deb`。中身は `/usr/share/APPLaunch/{bin/zcode（起動
  スクリプト）,lib/zcode/zcode,applications/zcode.desktop,share/images/zcode.png}`。起動スクリプトは
  `~/code` を作ってそこを作業フォルダにし、標準エラーは `$XDG_RUNTIME_DIR/zcode.log`（RAM）へ。
  実行環境（llrt・tsc・zc-remote）は .deb に入れない（`tools/install-runtimes.sh` で別に入れる）。
  CI は `./build.sh 0.0.0-ci` で .deb の中身と権限まで確かめる

## 次にやること

- 段階 3 を実機の「zcode (dev)」で確かめる: F5・Ctrl+C・F12・F11、端末の出力が流れている間の
  打鍵の遅延、APPLaunch から起動したときのロケール（端末の日本語の折り返し）
- ハイライトの実機の計測は済み（`docs/measurements.md` §6）

## 段階 3 の `zc-remote`（D5）で分かったこと（2026-11-17）

- 端から端までの試験（本物の `zc-buildd` をループバックに立て、Rust / C を作って受け取る、日本語の行の
  型エラーの桁、途中で切れても attach で続く）は `zstd` が要る。開発コンテナ（`cz-dev`）には無いので、
  ビルド係のイメージで回す: `zcode` で
  `wslc run --rm -v "${PWD}:/src" -w /src/remote --entrypoint bash cz-builder:latest -c 'CARGO_TARGET_DIR=/tmp/t ZC_E2E_REQUIRE=1 cargo test --locked --workspace'`
  （`ZC_E2E_REQUIRE=1` だと、道具が無いときに飛ばさず落ちる）
- `zc-remote run` は `execv` で実行ファイルに置き換わる（std の exec は ENOEXEC で `/bin/sh` に
  落ちるので使わない）。実行できなければ 126
- `zc-remote` の中身を変えて配るときは、`remote/Cargo.toml` の `[workspace.package] version` を上げてから
  作り直し、`runtimes.lock` の版と SHA-256 を書き換える（同じ版のまま中身だけ変えると、実機の置き場
  `zc-remote-<版>/` と食い違う）。開発コンテナの `remote/build.sh` は同じソースから同じ SHA-256 になる
  （2026-11-17、0.2.0 で 2 回作って確かめた）。0.2.0 = IPC 版 3（LSP）と言語 7 つを足した版
- 実行ファイル 1.77MB（aarch64）、待機中の RSS は x86-64 で約 3MB（実機は未計測）

## 型の情報（LSP、2026-11-17、ブランチ `zcode-lsp`、`docs/lsp-design.md`）

> 2026-11-18 に全言語へ広げた（下の「型の情報を全言語へ」）。この節の「Rust だけ」は v1 の話。

- **ユーザーの決定**: v1 は Rust（rust-analyzer）だけ。Rust のファイルを開いたら（`Warm`）ビルド係が
  そのプロジェクトの rust-analyzer を裏で起動する（コンテナと同じ寿命）。キーは Ctrl+H 型と説明・
  Ctrl+D 定義へ・Ctrl+R 使っている所・Ctrl+T 名前を探す・F8 / Shift+F8 次 / 前の診断（手元だけ・オフラインでも効く）。
  補完は rust-analyzer の候補が届いたら小窓に足す（単語補完はすぐ出る）
- 関門の実測（`docs/measurements.md` §13）: 1 vCPU・3GiB で、ripgrep を冷えた状態から索引しつつ F5 の
  ビルドを同時に回しても最大 1.4GB・OOM 0。rust-analyzer は std だけで約 700MB。イメージは +110MB
  （展開後 1.63GB。rustup の `rust-analyzer` と `rust-src` の component）
- 受付（`zc-buildd/src/lsp.rs`）: rust-analyzer は同時に 1 つ。木はジョブと別（`proj/<id>/lsp`）、target も
  別（`lsp-target`）。最初の索引が済むまで「準備中」で返す。位置を UTF-16 に直すのはここだけ
  （道の全部は UTF-8 のバイト位置）。CPU の通算を `cpu_ms`・`/v1/status` の `lsp_cpu_ms` で出す
- DO: LSP は中継するだけ（keep-warm の動きに数える、1 日のジョブ数には数えない）。上限なら DO が
  `lsp_result {limit}` で返す。受付の `cpu_ms` の増えた分を CPU として数える（`Meter.addLspCpu`）
- IPC は**版 3**（`Lsp`・`LspResult`・`LspState`）。**zc-remote を先に入れ替えてから zcode を入れる**
  （版 3 の zcode は版 2 の serve と話せない）
- zcode（`editor_lsp.rs`）: 頼むだけで待たない。頼んだときの版（hover・定義・補完はカーソルも）が
  変わっていたら答えを捨てる。「上限・オフライン・認証・設定が無い」は 1 回だけ、「準備中」は毎回知らせる。
  定義がプロジェクトの外ならステータスバーに「定義は <場所>:<行>」（タブは作らない）。戻る操作は無い
- 本物の rust-analyzer の試験はビルド係のイメージの中で回る（`tests/lsp.rs`・`e2e.rs`）。開発コンテナの
  rustup の `rust-analyzer` は代理だけ（component が無い）なので、試験は「動くか」で見て飛ばす
- **deploy が要る**（イメージと Worker）。未確認: Cloudflare の 1 vCPU での冷えた起動の時間、実機の打ちやすさ

## 外部ビルドを実機で通した（2026-11-17、Cloudflare）

- Worker を deploy し、workers.dev のホスト名に Zero Trust の self-hosted アプリ（Service Auth）を掛けた
  状態で、実機の `zc-remote run` が通った（Rust の hello を Cloudflare のコンテナでビルド →
  140KB を受け取って実機で実行）。手順は `docs/setup-remote-build.md`
- 実機での時間（Wi-Fi、`zc-remote` の CLI から計測）:

  | 場面 | 時間 |
  |---|---|
  | 冷えたコンテナからの初回の `run`（起動・ビルド・受け取り・実行） | 14.1 秒 |
  | 変更なしで `run`（結果の使い回し） | 0.31 秒 |
  | 1 行変えて `run`（温まったコンテナで差分のビルド） | 0.42 秒 |
  | 型エラーの `check` | 0.13 秒 |

- CLI は同じ診断を 2 回表示する（ログの行と診断のまとめの両方）。直すかは未定
- いろいろな形を実機（2 号機、Wi-Fi）で試した（2026-11-17、すべて温まったコンテナ）:

  | 形 | 結果 |
  |---|---|
  | Rust・crates.io の依存（itoa）あり、初回の `run` | 1.53 秒で通る（コンテナから crates.io に届く） |
  | Rust・依存の多い crate（regex）、初回の `run` | 8.6 秒（584KB を受け取る） |
  | Rust の `test`（1 つわざと落とす） | 失敗の場所（`src/lib.rs:9`）とメッセージ、通過 1 / 失敗 1。終了コード 1 |
  | Rust の `check`（警告だけ） | 0.20 秒、警告の位置付きで終了コード 0 |
  | C・2 ファイル + ヘッダの `run` / コンパイルエラー | 0.23 秒 / 0.11 秒（`util.c:2:32` の誤り） |
  | TS・npm の依存（nanoid）ありの `run` / 型エラーの `check` | 0.80 秒 / 0.21 秒（TS2345 の位置） |
  | TS・依存なし（実機の `tsc` → LLRT、LLRT の型定義） | 0.86 秒（`--lib dom` の 3.8 秒から大きく減った） |
  | ビルド中に Ctrl+C（SIGINT） | 「取り消した」、走っているジョブ 0、続けての `run` も通る |
  | `build` と `check` を同時に | 両方通る（3.3 秒） |
  | オフライン（行き先の名前が引けない） | すぐ（0.07 秒）「前の版がある。--offline-ok を付ける」で終了コード 3。`--offline-ok` で前の版を実行 |
  | `serve` のメモリ | RSS 4.2MB、最大 10MB（受け取り中）、Pss 2.6MB |

- **見つけて直した**: npm の依存がある **JS** が、ビルド係で `--checkJs` の型検査に掛けられて落ちた
  （LLRT の `process` が TS2591）。JS は `--allowJs` だけ（構文の誤りだけ）にした。deploy し直して、
  実機で通ることを確かめた（2026-11-17）
- **deploy し直しても、温まっているコンテナは古いイメージのまま動き続ける**（`durable_object` の
  方式では、走っているコンテナを差し替えない）。新しいイメージは、コンテナが眠った後（最後に使ってから
  10 分、`KEEP_WARM_S`）の次の起動から。新しいイメージでの最初の起動は 38 秒かかった（イメージを
  取ってくる分）。急ぐなら DO にコンテナを止めさせる口を足す（C4 のときに検討）
- **zcode が起動した `serve` は、zcode が終わるときに SIGTERM で終わらせる**（`RemoteClient::shutdown`、
  `Screen::stop` から）。serve は Esc 長押しで一緒に終わるよう zcode と同じプロセスグループにいるが、APPLaunch は
  アプリの**プロセスグループの全員が終わるまで**「loading...」のまま待つ（ログの `external app group drained`）。
  残すと serve の無通信での終了（180 秒 + α）まで固まった（2026-11-17、2 号機で 4 分 24 秒）。ほかが起動した
  serve（CLI の `--detach`）には触らない
- 環境変数（`ZC_REMOTE_URL` など）は `serve` を起動するときに読まれる。動いている `serve` には効かないので、
  試すときは先に `zc-remote stop`

## 打鍵が止まったときの型検査（2026-11-17、ブランチ `zcode-auto-check`）

- `remote.json` の `check_on_save` に `idle` を足した（保存時に加えて、打鍵が止まったときも）。既定は
  `always` のまま（保存時だけ）。zcode は設定を読まない: `SubmitFlags::AUTO` の依頼を serve が
  `idle` のときだけ受け、ほかは `NotApplicable` で断る。zcode は断られた・届かない（`Ok`・`Failed`・
  `Cancelled` 以外）ら次の保存まで休む。`remote.json` が無い人には、専用スレッドも serve も作らない
- zcode: `remote` のある言語で編集したら `TimerId::AutoCheck` を 1200ms（`editor::AUTO_CHECK_IDLE`）で
  仕掛け直すだけ（打鍵ごとの仕事は版の比較とタイマー）。鳴ったら、未保存のタブの写し
  （`snapshot_lines`）を `RemoteJob::overlay` に入れて頼む。バイト列にするのは専用スレッド（合計 1MiB
  まで。超えたら送らない）。前に頼んだ版のまま・同じプロジェクトでほかの相手のジョブ（F5 のビルド）や
  F6 の試験が動いている間は頼まない。診断の基準は頼んだときの各タブの版（`MyJob::bases` → `bind`）。
  進み具合・知らせ・オフラインはステータスバーに出さない（波線と `⊗ n` だけ）。「zc-remote が無い」は
  次の保存時の check の終わりに出す
- IPC は版 2: `Submit` の後ろに重ね（絶対パス + 中身）。serve は版 1 の相手も受ける（`Hello` を相手の
  版で返す）。新しい zcode は古い serve とは話せない（版が違う → 実機の構文チェックに回る）ので、
  **zc-remote を先に入れ替え、`zc-remote stop` してから zcode を入れる**
- serve: 走査のあとで目録の同じパスを重ねの大きさと SHA-256 に差し替え（`scan::apply_overlay`）、
  中身は RAM から送る。ハッシュの覚えはディスクのまま。目録に無いファイル（除外・まだ無い）と根の
  外のものは捨てる。依頼は `MAX_REQUEST_FRAME`（256KiB + 1MiB）まで読む
- Worker: 1 日の上限（400）は `check` を数えない（build / test だけ）。deploy し直すまで効かない
- 実機（2 号機・Wi-Fi、2026-11-17）: 保存せずに未定義の名前を打つと、打ち終えて 3 秒後の画面に赤い波線と
  ステータスバーの誤り（`cannot find value ...`）が出ていた。消すと波線も消える。未確認: 打鍵中の遅延・
  `idle` での電池

## ビルド係の言語を足した（2026-11-17、ブランチ `zcode-remote-langs`）

- 決めたこと: Python（pyright）・Shell（shellcheck）は **check だけ**（実行は実機のまま）。C++ は C と同じ
  形。Go・Zig・MoonBit は check・build（aarch64）・test（x86_64）。Ruby は check（`ruby -wc`）だけで、実行は
  実機の ruby（まだ入っていない）。表と細かい決まりは `docs/stage3-design.md` §4.4、根は §7.2、イメージは §6.4
- **MoonBit は native でクロスビルドできた**（JS + LLRT にしなかった）: `MOON_CC=aarch64-linux-gnu-gcc` を
  渡すと、moon が x86_64 用の `libmoonbitrun.o` を使わずランタイムを C のソースから作る。この版の moon は
  `moon.mod.json` を断り（`moon.mod` に移す）、単独の `.mbt` は check できるが build できない（`.mbtx` に
  写して作る）。MoonBit に `/* */` のコメントは無い
- 診断の桁の数え方（実物で確かめた。fixture は `remote/crates/zc-buildd/tests/data/langs/`、作り方は同じ所の
  `gen.sh`）: pyright = 0 始まりの UTF-16、shellcheck・MoonBit = 1 始まりのコードポイント（タブも 1）、
  g++・Go・Zig = 1 始まりのバイト、ruby = 桁なし（`^` の行の空白の数がバイト）
- 古い受付（このブランチより前）は知らない `lang` で接続全体を切る。`zc-remote` は「ビルド係が go に
  対応していない（イメージが古い）」にする。**新しい言語は deploy し直してから**。試験は
  `ZC_E2E_OLD_BUILDD=<古い zc-buildd>` を付けると e2e で確かめる（前のイメージの `/usr/local/bin/zc-buildd`）
- Python・Shell も保存のたびにまず `zc-remote` に頼む（届かなければ今の実機の check）。F6 は
  `RemoteLang::has_tests` の言語だけ（C も「試験を実行できない」になった）
- イメージ: 展開後 1.52 → 2.26GB、送る形 486 → 705MiB。手元の冷えた起動は差なし（約 0.5 秒）。Go は冷えた
  キャッシュだと標準ライブラリから作るので、1 CPU で `go vet` 7.7 秒・`go test` 13 秒（温まれば 0.1 秒以下）。
  標準ライブラリを前もって作ってイメージに入れると +360MB なので入れていない（C4 のスナップショットで温まる）

## ビルド係の費用の上限（2026-11-17、ブランチ `zcode-cost-cap`）

- **ユーザーの決定**: 安いコンテナにし、**月の超過は 5 ドルまで**（Workers Paid の 5 ドルと合わせて
  月 10 ドル前後）。値は全部 `remote/worker/wrangler.jsonc` の `vars`（人向けは `docs/setup-remote-build.md`
  §2.6、設計は `docs/stage3-design.md` §6.6）
- 大きさは custom の **1 vCPU・3GiB・12GB**（`INSTANCE_VCPU`・`INSTANCE_MEMORY_MIB`・`INSTANCE_DISK_MB`。
  `INSTANCE_TYPE` に名前を書けばそちら）。custom は 1 vCPU あたり 3GiB 以上（外れた値は既定に戻してログ）。
  `durable_object` 方式の `start()` は `basic` を受けないので名前の表に入れていない。keep-warm は **300 秒**
- 数字（料金表からの計算）: 1 vCPU・3GiB はメモリ 0.027 ドル / 時（`standard-4` は 0.108）。含まれる
  25GiB 時間（約 8 時間）の後、超過 5 ドルまでで約 190 時間（メモリだけ）・約 175 時間（ディスク 12GB 込み）。
  CPU はジョブが走っている 1 時間で 0.072 ドル
- **ビルドは `standard-4` より遅い**（deploy 後に 2 号機・Wi-Fi で測った。2026-11-17）:

  | 場面 | 1 vCPU・3GiB | `standard-4`（前の表） |
  |---|---|---|
  | Rust の hello、冷えたコンテナからの `run` | 2.21 秒（DO が止めた後。起動・ビルド・受け取り込み） | 14.1 秒（deploy 直後の最初の起動） |
  | 1 行変えて `run` | 0.42 秒 | 0.42 秒 |
  | 型エラーの `check` | 0.19 秒 | 0.13 秒 |
  | regex の初回の `run` | **22.8 秒** | 8.6 秒 |
  | regex を変更なしで `run` | 1.15 秒（583KB を受け取る） | — |

  小さな差分のビルドと check は変わらず、依存の多い初回だけ約 2.7 倍。`/v1/usage` はメモリ 0.039GiB 時間
  （約 47 秒 × 3GiB）で、3GiB の割り当てと合う
- deploy 後に確かめた（2026-11-17）: custom の `instance` は受け付けられた。最後のジョブから約 5 分で DO が
  `destroy()` し、`/v1/usage` の `running` が false になった。その後の `run` で次の `start()` も通った。
  `BudgetLedger` は `exports` で作られた（deploy の出力に「Created: BudgetLedger」）。`vcpu_min_est` は
  ジョブ中に読むと仮の延長込みの値で、後で読むと減ることがある（0.7 → 0.42）。未確認: ダッシュボードの
  Containers の使用量との突き合わせ、上限に達したときの実機の表示
- 守りの形（`remote/worker/src/budget.ts`）: 実機ごとの DO が自分の使用量を SQLite で計り（`Meter`。
  メモリ・ディスク = 動いている時間 × 割り当て、CPU = ジョブが走っていた時間 × vCPU の多めの見積もり）、
  アカウントに 1 つの台帳の DO（`BudgetLedger`、名前 `budget`）へ**合計の写し**を送る（差分ではないので
  届かなくても次で追いつく）。上限は**アカウント全体で 1 つ**（実機ごとだと 2 台で 10 ドルになるため）。
  判断は手元の値（自分の分 + 前に聞いたほかの分）でする: 受け付けの途中で外へ聞くと、同じ接続の次の
  メッセージが割り込むため。コンテナを起こす前だけは台帳の返事を待つ（その間のメッセージは queue にたまる）
- 断り方: 新しい `job`（check も）に `error {job, code:"limit", message, retry_after_s}`、冷えたコンテナは
  起こさず job の無い `error {limit}` を送って 4429 で閉じる。`zc-remote` は両方とも今の約束のまま「上限」
  （終了コード 5）として文を表示する（job の無いほうは「（あと N 秒）」が付く）。zcode の保存時の check は
  `Limit` を黙って捨てる（手元の構文チェックにも回らない。変えるなら zcode 側）
- **DO が自分でコンテナを止める**ようにした: コンテナが動いている間は alarm を 30 秒ごとに掛け続け、最後の
  動きから `KEEP_WARM_S` 過ぎたら（上限に達していればジョブが終わり次第）`destroy()`。止めた時刻を正確に
  数えるためと、「alarm が DO の動きとして数えられ、setInactivityTimeout が延びるか」（未確認）に費用が
  左右されないため。setInactivityTimeout は守りとして残す
- 見込みは `GET /v1/usage`（Access の内側、JSON。`month`・`usage.memory_gib_h`・`usage.vcpu_min_est`・
  `overage_usd.total`・`devices` など）。`zc-remote status` はまだ表示しない


## コードのフォント（2026-11-18、ユーザーの決定）

- コードと端末は、英字 **Cozette**（BDF 6×13、MIT）・日本語 **PixelMplus12**（M+ FONT LICENSE。点の字の
  TrueType を 12px で、濃度を 0 か 255 に）。行の高さ 13px。DejaVu 10px は `+` の横棒などが薄く読みにくかった。
  比べた 23 書体と理由は `docs/measurements.md` §15
- .deb は実行ファイルの隣の `fonts/`（`/usr/share/APPLaunch/lib/zcode/fonts/`）に入れ、ライセンスは
  `/usr/share/doc/zcode/`。フォントは git に入れず、`tools/fetch-fonts.sh` が GitHub の配布物を取って
  SHA-256 で確かめ、`out/fonts/` に置く（`build.sh` と CI が呼ぶ）。Cozette は起動時に全部読むので、
  `tools/subset_bdf.py` でエディタで使う範囲（1,495 字）に絞る（実機で約 40ms 短い）
- zcode は起動時に `fonts/` を探し（`zcode::fonts`、`--font-dir` / `--no-bundled-font`）、無ければ DejaVu の
  まま。同梱のフォントは**コードの大きさ（`FontConfig::code_px` = `CODE_PX`）のときだけ**使う。タブ・ツリー・
  ステータスバーの小さな字は DejaVu のまま（BDF は大きさを変えられないので、全部に効かせると 13px になる）
- 行の高さは `EditorScreen::set_code_font` で、開いているタブ・後で開くタブ・ターミナル（`TerminalPanel::set_font`）に
  効く。下のパネルは端末の部分を既定の 66px に入る行数（13px なら 5 行）にする
- 日本語の字は Cozette の行（ascent 10）より 1px 背が高いので、下の余り（descent）の分まで下げて上が切れない
  ようにしている（`zc-font` の `mono_cjk`）
- 試験: 正解画像の大半は DejaVu のまま（`FontConfig::default()`）。同梱のフォントは `codefont-run.png`
  （`tests/terminal.rs`）だけで、`out/fonts/` が無ければ飛ばす（CI は `ZCODE_REQUIRE_FONTS=1` で落とす）。
  フォントの見比べは `cargo run -p zcode --example fontpreview -- <out.png> --bdf <BDF> --line 13 --cjk <TTF> --cjk-px 12 --crisp 1`

## 区画のあいだの移り方とフォーカスの見せ方（2026-11-18、ユーザーの決定）

- 役を 3 つに分けた（`commands.rs` の「表示」、`EditorScreen::pane_command`）:
  - 移る: Ctrl+1 ツリー・Ctrl+2 エディタ・Ctrl+3 ターミナル。ツリーとターミナルは閉じていれば開く。
    もう居る区画の番号は何もしない
  - 開閉: Ctrl+B（ツリー）・F12（ターミナル）。**フォーカスがどこでも同じ**に開閉し、開いたらそこへ移る。
    フォーカスのある区画を閉じたらエディタへ。F12 をエディタから押しても、開いていれば閉じる（前は移った）
  - 最大化: F11 でいまの区画を最大化 / 戻す。エディタはツリーとパネルを隠すだけ（開閉の状態はそのまま、
    `editor_max`）、ターミナルは前からの全画面、ツリーは**フォルダを開く画面**（`zc_ui::FolderPicker`。
    Enter 入る・BS 上へ・Space で選んだフォルダをツリーの根にする・Esc / F11 で戻る）。
    一覧の先頭は `.`（いまいるフォルダ。2026-11-18、ユーザーの要望）で、選んで Enter でそこを根にする。下にフォルダが
    無いところでは `.` が最初から選ばれている（入って Enter だけで開ける）。`.` を選んでいる間はステータスバーの案内も
    「Enter ここを開く」になる最大化の中で別の区画へ
    移る・開閉すると、最大化をやめてから動く
  - Ctrl+E は外した（Ctrl+1 と Ctrl+B で足りる）。Ctrl+B を押し違えた勘違いから Ctrl+E を案にしたが、ユーザーは
    今の Ctrl+B を残すと決めた
- これらのキーは**ターミナルの中・フォルダを開く画面でも zcode が先に受ける**（`is_pane_command`。一覧の小窓
  ＝アウトライン・試験・LSP の一覧を開いている間は小窓が受ける）。シェルの Ctrl+B（1 字戻る）は使えない（← で代わる）
- フォーカスの見せ方は、6 案（見出し・減光・現在地・広げる・印・縁取り）をモックで比べて **C（現在地）+ F（縁取り、
  上の一辺）** に決めた（モックは Artifact「zcode フォーカスの見せ方」「zcode 現在地と縁取り」）
  - 現在地: ステータスバーの左端 48 画素に、区画の札（印 7×6 と番号 3×5）を 3 つ（`zc_ui::PaneMap`）。いまの区画は
    白地にバーの色で抜く、開いている区画は薄い白、閉じている区画はさらに薄く。ショートカット一覧・控えを戻すかの
    問いの間は出さない
  - 縁取り: 移った先の区画の上の辺を 3 画素、ステータスバーの青を少し明るくした色で光らせ、100ms ごとに 3 段で薄めて
    消す（`TimerId::FocusFlash`）。段ごとに区画の見出しだけ描き直させ（`FileTree::invalidate_head`・
    `TerminalPanel::invalidate_head`・タブバー）、その上に重ねる。液晶は行の範囲で送るので、横の辺だけにして
    1 段あたり見出しの 10〜13 行の転送で済ませた。同じ段の間に見出しがほかの理由で描き直されると、その段は光が消える
- 正解画像: `focus-flash.png`（最初の段）と `folder-picker.png`。ステータスバーの現在地で、ステータスバーの出る
  正解画像は全部描き直した
- 未確認: 実機での光の見え方と速さ、Ctrl+数字が実機のキーボードで届くか（ドライバの通常レイヤーの 1〜0）

## 動作確認のサンプル（2026-11-18）

- `samples/trial/` に言語ごとのサンプル（Python・Shell・Rust・C・C++・Go・Zig・MoonBit・Ruby・JS・TS・npm の依存つき TS・
  JSON・TOML・Markdown）と、わざと間違えた `errors/` がある。中身と試すことは `samples/trial/README.md`
- 実機の「zcode (dev)」は `~/.cache/zcode-dev/trial` を開く（`~/.config/zcode-dev/args`）。写すときは
  `tar -C samples -cf - trial | ssh <実機> 'cd ~/.cache/zcode-dev && tar -xf -'`
- 2026-11-18 に 2 号機で、F5・保存時の検査・F6（Rust・Go・Zig・MoonBit）が通り、`errors/` は全部エラーになることを
  確かめた。Ruby の F5 は実機に `ruby` が要る（`sudo apt install ruby`、約 35MB）
- MoonBit の `moon.mod` に `preferred_target = "native"` を書くと、ビルド係の check が `mooninfo` を呼んで落ちていた
  （`--no-mbti` を付けて直した。`remote/crates/zc-buildd/src/runner/moonbit.rs`）

## 型の情報を全言語へ（2026-11-18、ユーザーの指示、`docs/lsp-design.md` §9）

- 言語サーバーは `zc-buildd/src/lsp/servers.rs` の表（`Spec`）で決める。橋渡し（`lsp.rs`）はどの言語でも同じ。言語は
  パスの拡張子で決めるので、zc-wire・IPC・Worker は変えていない。足し方は lsp-design.md §9.2
- 対象: Rust（rust-analyzer）・Python（pyright）・JS / TS（TypeScript 7 の `tsc --lsp --stdio`）・Go（gopls）・Zig（zls）・
  C / C++（clangd）・Shell（bash-language-server）・Ruby（ruby-lsp）・MoonBit（moon-lsp）。実機側は
  `RemoteLang::has_lsp`。全部、本物のサーバーで hover と定義へを確かめた（`tests/lsp_langs.rs`、イメージの中で
  `ZC_E2E_REQUIRE=1`）
- **ビルド係のイメージは 1 つのまま**（ユーザーと確認。言語ごとに分けると温まっている間の費用が増え、冷えた起動も言語ごと）。
  展開後 2.38 → 2.68GB（+300MB）。clangd は Debian の apt だと +270MB（libllvm19 ほか）なので、clangd/clangd の静的リンクの
  配布物を strip して入れた（79MB）。distroless は、シェル・apt のクロスの gcc・ruby・`npm test` の `sh -c` に頼るので合わない
  （ベースの層は gzip で約 29MB しかない）
- 分かったこと: tsc は hover を plaintext で頼むとシグネチャと説明を区切らずにつなぐ（Markdown を頼んで受付で地の文にする）。
  ruby-lsp は Gemfile が無いと索引を作らず（空の Gemfile を `BUNDLE_GEMFILE` で）、トップレベルの `def` は追わず、`tmp` という
  フォルダの下は索引しない（試験の作業フォルダは HOME の下）。moon-lsp は `mooninfo` と core の wasm 版が無いと何も答えない。
  clangd は x86_64 の C++ の見出しが無いので `--target=aarch64-linux-gnu`。bash-language-server と ruby-lsp は開いた直後の
  hover が空のことがある
- zc-remote は 0.3.0（`runtimes.lock` も）。補完の小窓の言語サーバーの札は「ls」（前は「rs」）
- 実機（2 号機、Cloudflare 経由、2026-11-18）で serve に IPC で直接頼んで確かめた: Python・TS・JS・Go・C・Zig・Shell・Ruby は
  hover と定義へが約 2 秒（最初の 1 回、サーバーの起動込み）、Rust は 12 秒（rust-analyzer の索引待ち）。MoonBit は、受付が木を
  そろえるたびに moon-lsp の `_build` を消していて、別のパッケージの呼び出しに答えなかった → `Spec::keep` で直した。直した後（#18・#19 の deploy の後）は
  Cloudflare 経由で別のパッケージの hover・定義へも 0.1 秒で答えた。ただし冷えたコンテナの最初の 1 回の hover は 25 秒の時間切れになった
  （moon-lsp の最初の検査が 1 vCPU で遅いと思われる。2 回目から速い）。言語サーバーのエラーの知らせは `lsp_state` の `message` で実機へ届く
- **未実施: deploy**（イメージ）。手元のイメージは `cz-builder:lsp-all`。Cloudflare の 1 vCPU での準備の時間、実機での見え方は未確認
  （2026-11-18 の後半に deploy 済み。下の追記）
- 問い合わせ中の小窓（2026-11-18、ユーザーの決定）: 答えが出るカーソルの下に、250ms 後から点の輪の小窓を出す（案 C）。
  どの打鍵でも消す。失敗は 1 秒だけ赤い ×。詳しくは lsp-design.md §9.1.1。正解画像は `render_screen` がまっさらな画面に
  変わった所だけを描くので、2 枚目を撮る前に `on_glyphs_ready()` で全体を描き直させる

## 大きなファイルのメモリ（2026-11-19、ブランチ `zcode-mem-large-files`）

- 2 号機で実測（`smaps_rollup` の匿名メモリ。6.5MB・10 万行のテキストを開く）: 約 24MB → 約 8MB（RSS 28.7 → 12.6MB）。
  単語がすべて別名のファイルは約 35MB → 約 8.5MB。小さいファイルは約 1MB のまま
- 効いたこと: (1) 読み込みで同じファイルを 2 回読んでいた（文書用と書き込み層の記録用）のを 1 回にした
  （`DocBackend::load_noting`。記録も文書にしたのと同じバイト列から取る）。(2) 読み込み後に `malloc_trim(0)`
  （batch スレッドのアリーナに解放済みの大きな領域が残っていた）。(3) 単語補完の索引は行数が
  `MAX_INDEXED_LINES`（5 万行）を超える文書では持たない。行ごとに `Vec` を持つので 10 万行で 7MB 以上。
  上限超えでは補完は言語のキーワードだけになる
- Markdown（0.7MB・約 5 万行）: 読み込み中のピーク RSS（`VmHWM`）約 24.5MB → 約 13.1MB、安定後の匿名メモリ約 11.1 → 7.9MB。
  原因は pulldown-cmark が渡した文章の構文木を丸ごと作ること。全体の解析を窓（`WINDOW_LINES` = 2048 行、
  最後の外側のブロックは次の窓でやり直す）に分けた（`zc-markdown` の `parse_windowed`）。参照リンクの定義らしい行が
  ある文書、行数が窓の 2 倍以下の文書は従来どおり 1 回で解析する。窓分割と一括解析が一致することはランダムな文書
  1,500 件で試験している。batch の解析の後にも `malloc_trim`
- 測り方: ベンチ画面
  （`--bench editor-*`）は引数のファイルを開かないので、大きなファイルの測定は通常起動で `--idle <秒>` を付けて行う

## Tab の字下げと ZClaw への送信（2026-12-14、ブランチ `zcode-tab-indent`、ユーザーの指摘）

- Tab（`crate::indent`）: 次の字下げ位置は**表示の桁**で数える（全角は 2 桁。前は文字数で数えて
  ずれた）。1 行の中を選んで Tab は、選んだ字を消さずにその行を 1 段下げる（前は空白に置き換えていた）。
  字下げの中の BackSpace は手前の段まで戻る（半端な字下げが Enter で広がらない）
- 開いたファイルの字下げ（タブか、空白 2・4・8）を中身から読み、言語の既定より優先する（`indent::detect`。
  空白で字下げした行が 3 行以上あるときだけ。コードブロックの中は数えない）
- Markdown: `:` などで終わる行のあとの Enter で深くしない（`Lang::deepens`）。箇条書きの行の Tab /
  Shift+Tab はカーソルの位置によらず項目ごと 1 段動かす
- プレビューのカーソル行（`mdlayout.rs`）: 行頭の空白と記号は本文の**左**に出し、本文の位置を
  カーソル行でないときとそろえる。前は入れ子の深さに空白の幅を足していたので、Tab のたびに行が
  大きく右へ飛び、カーソルが離れると戻って見えた。記号は左の余白の半分まで（チェックボックスの行は本文が少し右へずれる）
- ZClaw に送る（Alt+Z、`crate::zclaw`）: ステータスバーに指示の入力欄（空なら要約）。いまのタブの中身
  （48 KB まで）を ZClaw の設定 `~/.zeroclaw/zclaw_ui.tsv` の送り先へ `POST /webhook?agent=…`
  （`{"message": …}`、ペアリング済みなら `Authorization: Bearer`）で送り、返事を `zclaw-<名前>.md`
  の新しいタブ（保存していない文書）に出す。待つのは専用のスレッド（最大 200 秒）。送り先は同じ機械の
  中（127.0.0.1・localhost・::1）だけ。トークンは送るときに読むだけで、ログにも画面にも出さない。
  セッションは `zcode`（ZClaw のチャットの `zclaw-ui` とは分ける）
- 入力欄は英数だけ（SKK は効かない）。日本語の質問を打てるようにするのは次の課題
- 字下げの色帯（2026-12-15、`zc_ui::indentguide`、`docs/indent-mock.html` の案 A をユーザーが選んだ）:
  行頭の空白を、文書の字下げ幅 1 段ごとに薄い色（青・緑・黄・紫で回る）で塗り、空白に点を打つ。
  段に割り切れない余りの空白と、混ざったタブ（タブの文書なら空白）は赤（「ずれ」）。空白だけの行は塗らない。
  全部の言語のソース表示の全部の行と、Markdown のプレビューのカーソル行だけ（`EditorView::set_indent_guide`。
  組み方がカーソルに依る `LineLayouter` ならカーソル行だけ）。ずれのある行があればステータスバーに赤い
  「ずれ N」の札（Markdown はコードブロックの中を数えない。版ごとに 1 回数える。札を出すときは右の UTF-8 を外す）。
  CommonMark の `1. ` の下の 3 空白の入れ子も、2 空白の文書ではずれに数える（いまは割り切り）
