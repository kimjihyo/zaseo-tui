# zaseo-tui

[Zaseo](https://github.com/kimjihyo/zed)(Zed + Paseo)의 경험을 터미널에서 그대로 쓰는 앱이에요. 창 하나에 워크스페이스 목록, 에이전트 채팅, 프로젝트·Git·PR·검색 패널, 에디터, 터미널이 들어 있어요.

- 채팅과 워크스페이스는 Paseo 데몬에 붙어요. Paseo 앱에서 보던 대화가 그대로 보여요.
- 에디터는 Neovim이에요. LSP, 저장할 때 포맷, diff 보기, 줄 코멘트가 들어 있어요.
- PR과 Stack은 `gh`로 GitHub과 맞춰요.

## 설치

macOS, Rust, Homebrew, npm이 필요해요.

```sh
script/setup     # Neovim 0.13, TypeScript 언어 서버, 구문 파서, git 훅
script/install   # 릴리스 빌드를 ~/.cargo/bin/zaseo 로
```

## 실행

```sh
zaseo            # 마지막으로 열었던 디렉토리
zaseo ~/Projects/foo
```

Paseo 데몬이 꺼져 있으면 켜고, 종료해도 데몬은 그대로 둬요.

## 단축키

앞 키는 `ctrl-a`예요. `ctrl-a ?`를 누르면 앱 안에서 전체 목록이 나와요. [docs/keys.md](docs/keys.md)에도 있어요.

- 이동: `ctrl-a h/j/k/l`로 옆 칸, `ctrl-a z`로 이 칸만 크게
- 패널: `ctrl-a e` 프로젝트, `ctrl-a g` Git, `ctrl-a r` PR, `ctrl-a /` 검색
- 파일 찾기: `ctrl-a p`
- 터미널: `ctrl-a t`
- 종료: `ctrl-a q`

목록에서는 Vim처럼 움직여요. `5j`, `gg`, `G`, `ctrl-d`가 되고 줄 번호는 상대 번호예요. 한글 입력 상태에서도 단축키가 먹어요.

`cmd` 단축키는 터미널이 넘겨줄 때만 돼요. 그래서 모든 기능에 `ctrl-a` 단축키가 따로 있어요.

## 설정

`~/.config/zaseo/config.toml`. 모두 생략할 수 있고, 아래는 기본값이에요.

```toml
[paseo]
address = "127.0.0.1:6767"
starts_daemon = true
# command = "/path/to/paseo"

[editor]
command = "nvim"
has_language_servers = true

[terminal]
# shell = "/bin/zsh"
```

에디터에 내 설정을 더하려면 `~/.config/zaseo/nvim/init.lua`에 쓰면 돼요. 기본 설정 다음에 읽어요.

## 개발

- [docs/architecture.md](docs/architecture.md): 구조와 규칙
- [docs/adding-a-feature.md](docs/adding-a-feature.md): 기능 붙이는 순서

```sh
script/check                    # 포맷·린트·테스트 (CI, 커밋 훅과 같음)
script/commit "feat: …"         # 포맷하고 커밋
cargo run --example look -- .   # 터미널 없이 화면 확인
```
