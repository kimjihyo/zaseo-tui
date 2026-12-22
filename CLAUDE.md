# zaseo-tui

Rust로 만든 터미널 앱. 구조는 [docs/architecture.md](docs/architecture.md), 기능 추가 순서는 [docs/adding-a-feature.md](docs/adding-a-feature.md).

- 커밋 전 검사는 `script/check` 하나. `script/commit "<메시지>"`가 포맷하고 커밋해요
- 커밋 메시지는 conventional commit 한 줄
- 상태는 `App::handle`로만 바꾸고, IO는 `runtime`에서만 해요
- 이름은 줄이지 않고, 주석은 "왜"만 써요
- 화면 문구는 영어, 문서는 한국어예요
- 테스트 데이터에 실제 회사·사용자 정보를 넣지 않아요
- 데몬(포트 6767)을 재시작하지 않아요. 돌고 있는 에이전트가 모두 죽어요
