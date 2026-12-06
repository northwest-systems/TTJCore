---
name: ttj
description: TTJ 2.0.0 に従う作業の計画、状態更新、レビュー、引き継ぎ、Knowledge・Artifact・Finding の記録を行う。TTJ の適用や準拠確認を求められた場合に使う。
metadata:
  version: "2.0.0"
---

# TTJ

依頼に該当する参照文書だけを読む。複数の操作を扱う場合は、その操作に必要な文書を追加する。規格全文や利用例の一括読み込みを通常の開始手順にしない。

- 指定 Ticket の作業文脈（active な `Knowledge` と当該 `Ticket.handoff`）から始める。担当 `Worker` を確認し、Worker の種類や実行環境によって業務規則を変えない。
- 最小作業単位は `Job`。成果物は `Project.artifacts[]`（`art-*`）に保管し、Task・Job の完了は `Job.evidence` 等の証拠と `criteria` で判定する。進捗率・進捗メッセージ・現在作業を別途記入しない。
- 権限・保存・排他・副作用制御は利用環境の契約に従う。このスキルだけで保証できない範囲は明示する。

| 依頼 | 読む文書 |
| --- | --- |
| セッション開始、作業継続、担当交代、`Ticket.handoff` による申し送り | [作業文脈](references/context.md) |
| Task・Ticket・Job の起票、範囲・権限・担当・依存の計画 | [計画](references/planning.md) |
| 状態更新、`block` 分類、完了判定、中止 | [状態と終了](references/state.md) |
| 任意の実行試行や待機の記録 | [Run](references/runs.md) |
| 停止、再試行、障害復旧、会話の切断 | [復旧と引き継ぎ](references/recovery.md) |
| Knowledge・Artifact・Finding の作成、世代更新、採用 | [長期資産（Knowledge・Artifact・Finding）](references/knowledge.md) |
| JSON の読み書き、ID・フィールド・ファイル分割 | [JSON 形式](references/format.md) |

## ユースケース

レビューを行う場合だけ [レビューの運用例](references/usecases/review.md) を読む。レビュー専用のデータ型や API は設けない。

会話や接続が途切れても、作業が継続可能なら担当 Worker は既存の Ticket と未完了 Job から続ける。

規格全文・利用例はスキル外の `docs/2.0.0/` 配下に分離してある。規格の監査や改訂では配布元の規格本文を正本とし、全項目の適合確認が依頼された場合に限り全体を対象にする。
