# 기능 붙이기

대부분의 기능은 아래 순서로 한 층씩 붙어요. 각 층은 따로 테스트돼요.

## 1. 할 일을 정의해요

- 사용자가 하는 일이면 `state/action.rs`에 `Action`을 더하고 `input/keymap.rs`의 `BINDINGS`에 한 줄 더해요. 도움말과 문서는 여기서 나와요. `script/keys`로 문서를 다시 만들어요.
- 파일·git·GitHub이 필요하면 `crates/repo`에 함수를 만들고 `TestRepo`로 테스트해요. 그다음 `state/job.rs`에 `Job`과 `Outcome`을 더하고 `runtime/jobs.rs`에서 이어요.
- 데몬이 필요하면 `crates/paseo`의 `Request`와 `Event`에 더하고 `FakeDaemon`으로 테스트해요.
- 에디터가 필요하면 `crates/editor`의 `Command`와 `nvim/lua/zaseo/bridge.lua`에 같은 이름으로 더해요. 편집 명령이면 `nvim/lua/zaseo/commands.lua`에 함수를 만들고 `BINDINGS`에 `Edit("이름")`으로 한 줄만 더하면 돼요.

## 2. 상태를 바꿔요

`state/app/`에서 해당 기능 파일이 `Action`과 `Outcome`을 받아요. 테스트는 `state/app/tests.rs`의 `Driver`로 키를 누르고 결과로 나온 `Effect`를 봐요.

```rust
let mut driver = Driver::connected();
driver.status(&[("a.rs", Change::Modified)]);
driver.press("ctrl-a g");
assert_eq!(jobs(&driver.press("j x")), [Job::Stage(vec!["a.rs".into()])]);
```

## 3. 그려요

`view/`의 해당 파일에서 그려요. 클릭할 수 있으면 `hits`에 넣어요. `view/tests.rs`에 스냅샷을 더하고 `INSTA_UPDATE=always cargo test -p zaseo --lib view`로 만든 뒤 `git diff`로 눈으로 확인해요.

## 4. 진짜로 돌려 봐요

```sh
cargo build && cargo run --example look -- . '^ag' 'jo'
```

키를 넣고 마지막 화면을 글자로 보여 줘요. **진짜 Paseo 데몬에 붙으니** 메시지를 보내는 키는 넣지 마세요. 층 사이를 잇는 흐름이 새로 생겼을 때만 `tests/program.rs`에 테스트를 더해요.

## 도는 시간을 짧게

- 고치는 동안: `cargo test -p zaseo --lib state::app`
- 커밋: `script/commit "feat: …"`. 훅이 `script/check`를 돌려요
