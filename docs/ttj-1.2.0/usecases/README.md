# TTJ 1.2.0 のユースケース

TTJ の Task・Ticket・Job・Run・Handoff を具体的な用途へ適用する例。レビューを含む個々の運用手順は、TTJ 共通規格の必須要件とは分けて扱う。依頼に関連する例だけを読む。

| 番号 | ユースケース |
| --- | --- |
| UC-01 | [基本の実行フロー](basic.md) |
| UC-02 | [複数 Worker による並列実行とファイル分割パターン](parallel.md) |
| UC-03 | [Ticket 間の依存関係（`depends_on` / `depends`）とブロック解除](dependencies.md) |
| UC-04 | [外部待機（`waiting`）と一時停止（`paused`）の使い分け](waiting.md) |
| UC-05 | [Job の失敗（`failed`）と同一 Ticket・同一 Worker 内での再試行](retry.md) |
| UC-06 | [会話切断後の既存作業の継続](continuation.md) |
| UC-07 | [Task 所属の揮発性 Handoff による引き継ぎ](handoff.md) |
| UC-08 | [単独 Job の中止（`canceled`）と Task 全体の中止](cancellation.md) |
| UC-09 | [レビュー結果の受領と指摘対応](review.md) |
| UC-10 | [Task 完了後の整理（Ticket 肥大化対策）](cleanup.md) |

共通規則は [規格本文](../specification.md)、保存形式は [JSON 参照形式](../json-format.md) を参照する。
