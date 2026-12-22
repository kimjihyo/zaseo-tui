# 구조

## 흐름

```
키·마우스·데몬·파일·Neovim ──Event──▶ App::handle ──Effect──▶ runtime
                                          │                      │
                                          ▼                      │
                                        view ◀── 화면 다시 그림   │
                                          ▲                      │
                                          └──────Event───────────┘
```

`App::handle(Event) -> Vec<Effect>` 하나로만 상태가 바뀌어요. 상태는 IO를 모르고, 하고 싶은 일을 `Effect`로 돌려줘요. `runtime`이 그 일을 하고 결과를 다시 `Event`로 보내요. 그래서 대부분의 동작을 프로세스 없이 밀리초 단위로 테스트할 수 있어요.

## 크레이트

- `crates/app`: 앱
  - `input/`: 키 이름, 단축키 표, `5j` 같은 모션
  - `state/`: 화면에 보이는 모든 것의 상태. `state/app/`이 이벤트를 기능별로 나눠 받아요
  - `view/`: 상태를 그려요. 그리면서 무엇이 어디 있는지(`hits`)를 마우스용으로 남겨요
  - `runtime/`: 터미널, 백그라운드 작업, Neovim·셸 프로세스, 데몬 연결, 파일 감시
- `crates/paseo`: Paseo 데몬 WebSocket 클라이언트와 채팅 타임라인. `testing::FakeDaemon`이 데몬 대역이에요
- `crates/repo`: 작업 디렉토리에 대해 알아내는 것 전부. git, diff, 히스토리 그래프, 검색, PR, 파일 감시
- `crates/editor`: Neovim을 자식 프로세스로 띄우고 화면 격자를 받아요
- `crates/shell`: 의사 터미널에서 도는 셸
- `nvim/`: 에디터 쪽 Lua. 바이너리에 들어가고 실행할 때 `~/.local/share/zaseo/editor`에 풀려요

## 기계가 지키는 규칙

- `state`와 `input`은 IO를 못 써요: `crates/app/tests/architecture.rs`
- 단축키 문서는 단축키 표와 같아야 해요: 어긋나면 테스트가 깨지고 `script/keys`로 다시 만들어요
- 단축키는 한 맥락 안에서 겹칠 수 없어요: `input/keymap.rs`의 테스트
- `unwrap`, `panic!`, 인덱싱, 긴 함수, 복잡한 함수는 clippy가 막아요: 루트 `Cargo.toml`
- 어떤 창 크기에서도 그리다 죽지 않아야 해요: `view/tests.rs`

## 알아 둘 결정

- **백그라운드 작업**: 같은 읽기 작업이 도는 중에 또 요청되면 끝난 뒤 한 번만 더 돌아요. 인덱스를 바꾸는 작업은 순서대로 하나씩 돌고, 새 검색은 앞 검색을 취소해요(`runtime/jobs.rs`).
- **GitHub 계정**: `gh`는 사용자의 로그인 셸로 실행해요. 디렉토리마다 계정을 고르는 셸 함수가 그대로 적용돼요.
- **PR의 Viewed 표시**: 앱이 켜져 있는 동안만 기억하고 GitHub에는 올리지 않아요.
- **diff**: 읽기 전용이에요. `enter`로 실제 파일의 그 줄로 가서 고쳐요.
- **좁은 창**: 포커스된 칸과 짝이 되는 칸만 보여요(`state/layout.rs`).
- **데몬**: 다른 앱과 돌고 있는 에이전트가 쓰므로 종료할 때 끄지 않아요.
