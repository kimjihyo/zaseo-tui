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
- 너비: 칸 사이의 경계를 마우스로 끌거나 `ctrl-a >`, `ctrl-a <`
- 새 채팅: `ctrl-a n`, 새 워크스페이스: `ctrl-a N`. 화면의 `+ New chat`, `+ New`를 눌러도 돼요.
  워크스페이스는 첫 메시지를 보낼 때 만들어지고, 이름과 브랜치 이름은 데몬이 그 메시지를 보고 지어요. 브랜치 이름을 직접 적었으면 그대로 써요. 보내기 전에 `esc`를 누르면 원래 채팅으로 돌아가요.
- 워크스페이스 보관: `ctrl-a X`(목록에서는 `x`나 선택한 줄의 `×`). `ctrl-a u`로 되돌려요. 워크트리는 지워지고, 커밋하지 않은 변경은 되돌려도 살아나지 않아요.
- 에이전트 멈추기: 채팅에서 `esc`. 일하지 않을 때는 입력칸에서 채팅 기록으로 가요.
- 패널: `ctrl-a e` 프로젝트, `ctrl-a g` Git, `ctrl-a r` PR, `ctrl-a /` 검색
- 파일 찾기: `cmd-p` 또는 `ctrl-a p`
- 명령 찾기: `cmd-shift-p` 또는 `ctrl-a :`
- 터미널: `ctrl-a t`
- 종료: `ctrl-a q`

목록에서는 Vim처럼 움직여요. `5j`, `gg`, `G`, `ctrl-d`가 되고 줄 번호는 상대 번호예요. 한글 입력 상태에서도 단축키가 먹어요.

### 파일·명령 찾기

`cmd-p`로 연 목록은 첫 글자에 따라 바뀌어요.

- `>` 명령, `@` 이 파일의 심볼, `#` 프로젝트의 심볼, `:` 줄 번호
- `main.rs:12`처럼 쓰면 그 줄로 열려요.

단축키가 있는 기능은 `>` 목록에서도 이름으로 실행할 수 있어요.

### 채팅 글 선택

채팅 글을 마우스로 끌면 선택되고, 버튼을 떼면 복사돼요. 화면 폭 때문에 끊긴 줄은 이어서, `▌` 같은 표시는 빼고 복사해요. 위아래로 벗어나게 끌고 있으면 스크롤하며 이어서 선택돼요.

### 입력칸

채팅에서는 에이전트가 한 일이 한 줄로 접혀요. 끝난 턴은 마지막 답만 남고, 그 위의 `▸ Edited 2 files and ran 3 commands`를 클릭하면 펼쳐져요. 대화 기록에서 `e`를 누를 때마다 전부 접기 → 단계 → 출력까지 순서로 바뀌어요. 그림은 iTerm2(3.6 이상)·kitty·Ghostty에서 바로 보이고, 클릭하면 원본이 열려요.

채팅, 커밋 메시지, 검색, 파일 찾기 같은 모든 입력칸에서 `cmd-a`로 전체, `shift`+방향키로 일부를 선택해요. `alt`나 `cmd`를 함께 누르면 단어나 줄 끝까지 선택돼요. 선택한 글은 `cmd-c`로 복사, `cmd-x`로 잘라내고, 그대로 입력하면 바뀌어요.

### 자동 완성

에디터에서 글자를 치면 언어 서버의 제안이 떠요. `enter`나 `tab`으로 받고, `ctrl-n`·`ctrl-p`나 방향키로 골라요. 필요한 import도 함께 들어가요. `ctrl-space`로 직접 띄울 수도 있어요.

언어 서버가 없는 파일에서는 열린 파일들에 있는 단어를 제안하고, 이때는 `tab`으로 받아요. 마크다운 같은 글 파일에서는 저절로 뜨지 않아요.

### 정의로 가기

`gd`나 `f12`를 누르면 언어 서버가 아직 준비 중이어도 기다렸다가 이동해요. 기다리는 동안 에디터 제목 옆에 `◌ Finding the definition · Loading…`처럼 나오고, 커서를 옮기면 취소돼요.

프로젝트에 TypeScript 7(`typescript`, `typescript-7`, `@typescript/native-preview`)이 설치돼 있으면 훨씬 빠른 그 서버를 쓰고, 없으면 vtsls를 써요.

### VS Code 단축키

`cmd-d` 다음 같은 단어 선택, `cmd-/` 주석, `alt-up` 줄 옮기기, `f12` 정의로 가기처럼 VS Code의 기본 단축키가 에디터에서 돼요. 이미 다른 뜻으로 쓰는 키만 달라요.

- `ctrl-g`는 Git 패널이라서 줄로 가기는 `cmd-k g`예요.

`cmd` 단축키는 iTerm2에서 돼요. 처음 실행하면 iTerm2가 키 설정을 바꿔도 되는지 물어요. **Allow Always**를 누르세요. zaseo가 켜진 세션에만 적용되고, 종료하면 풀려요.

- zaseo 안에서는 `cmd-t`, `cmd-w`, `cmd-n`, `ctrl-tab`처럼 iTerm2가 쓰던 키도 zaseo로 와요. iTerm2에 돌려주려면 아래 설정의 `left_to_terminal`에 적어요.
- `cmd-1`~`cmd-9`, `cmd-v`, `cmd-q`, `cmd-h`, `cmd-m`은 언제나 iTerm2나 macOS가 처리해요.
- 다른 터미널이나 tmux 안에서는 `cmd` 키가 오지 않을 수 있어요. 그때는 `ctrl-a :`로 명령을 찾아 쓰세요.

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

[keys]
left_to_terminal = []   # 예: ["cmd-t", "cmd-w"]
```

에디터에 내 설정을 더하려면 `~/.config/zaseo/nvim/init.lua`에 쓰면 돼요. 기본 설정 다음에 읽어요.

## 개발

- [docs/architecture.md](docs/architecture.md): 구조와 규칙
- [docs/adding-a-feature.md](docs/adding-a-feature.md): 기능 붙이는 순서

```sh
script/check                    # 포맷·린트·테스트 (CI, 커밋 훅과 같음)
script/commit "feat: …"         # 포맷하고 커밋
cargo run --example look -- .   # 터미널 없이 화면 확인 (데몬에 붙지 않음, LIVE=1이면 붙음)
cargo run --example demo -- 그림.png   # 대역 데몬에 샘플 채팅을 띄워 이 터미널에서 확인
```
