# 단축키

`crates/app/src/input/keymap.rs`에서 만들어요. 고치면 `script/keys`를 실행하세요.

## Anywhere

- `ctrl-a h`: Go to the pane on the left
- `ctrl-a j`: Go to the pane below
- `ctrl-a k`: Go to the pane above
- `ctrl-a l`: Go to the pane on the right
- `ctrl-a z`: Show only this pane, or bring the others back
- `ctrl-a m`: Hide this pane
- `ctrl-a >`: Widen this pane
- `ctrl-a <`: Narrow this pane
- `ctrl-a 1`: Show or hide the workspace list
- `ctrl-a 2`: Show or hide the chat
- `ctrl-a 3`: Show or hide the panel
- `ctrl-a 4`: Show or hide the editor
- `ctrl-a t`, `` ctrl-` ``: Show or hide the terminal
- `ctrl-a e`, `cmd-E`: Project panel
- `ctrl-a g`, `ctrl-G`: Git panel
- `ctrl-a r`: Pull request panel
- `ctrl-a /`, `cmd-F`: Search the project
- `ctrl-a p`, `cmd-p`: Find a file by name
- `ctrl-a c`: Comment on the selected lines
- `ctrl-a enter`: Put the comments in the chat input
- `ctrl-a C`: Discard the comments
- `ctrl-a ?`: Show these shortcuts
- `ctrl-a q`: Quit
- `ctrl-a ctrl-a`: Send ctrl-a to the editor or terminal

## Workspace list

- `o`, `enter`: Open the workspace, or fold the project
- `n`: New workspace on its own branch
- `x`: Archive the workspace

## Chat history

- `i`, `enter`: Write a message
- `tab`: Next chat
- `shift-tab`: Previous chat
- `n`: New chat
- `x`: Archive the chat
- `m`: Choose the model
- `t`: Choose how much it thinks
- `p`: Choose the permission mode
- `e`: Show or hide what tools did
- `y`: Copy the last reply
- `ctrl-c`: Stop the agent

## Chat input

- `enter`: Send
- `alt-enter`, `shift-enter`, `ctrl-j`: New line
- `shift-tab`: Next permission mode
- `tab`: Answer the permission request
- `esc`: Back to the history
- `ctrl-c`: Stop the agent

## Permission request

- `enter`: Answer
- `space`: Select one of several
- `tab`, `l`: Next question
- `shift-tab`, `h`: Previous question
- `esc`: Back to the history
- `ctrl-c`: Stop the agent

## Any panel

- `ctrl-p`: Project panel
- `ctrl-g`: Git panel

## Project panel

- `o`, `enter`: Open the file, or fold the directory
- `space`: Preview the file
- `l`, `right`: Expand
- `h`, `left`: Collapse, or go to the parent
- `a`: New file, or directory with a / at the end
- `r`: Rename or move
- `d`: Move to the trash
- `y`: Copy the path

## Git panel: changes

- `o`, `enter`: Show the file's diff
- `O`: Open the file
- `x`, `space`: Stage or unstage
- `X`: Stage everything
- `U`: Unstage everything
- `d`: Discard the file's changes
- `i`, `c`: Write a commit message
- `P`: Push
- `p`: Pull
- `f`: Fetch
- `tab`, `shift-tab`: Go to the history

## Git panel: commit message

- `enter`: Commit
- `alt-enter`, `shift-enter`, `ctrl-j`: New line
- `esc`, `tab`: Back to the changes

## Git panel: history

- `o`, `enter`: Show the commit's files, or a file's diff
- `O`: Open the file
- `l`, `right`: Expand
- `h`, `left`: Collapse
- `y`: Copy the commit's id
- `tab`, `shift-tab`: Go to the changes

## Pull request panel

- `o`, `enter`: Review the changed files
- `O`: Open on GitHub
- `c`: Check out the branch
- `r`: Refresh
- `s`: Sync the stack
- `b`: Rebase the stack
- `P`: Push the stack
- `S`: Create or update the stack's pull requests

## Pull request files

- `o`, `enter`: Show the file's diff
- `O`: Open the file
- `v`, `space`: Mark as viewed
- `l`, `right`: Expand
- `h`, `left`: Collapse, or go to the parent
- `esc`, `q`: Back to the pull request

## Search results

- `o`, `enter`: Open the match
- `i`, `/`: Edit the search
- `l`, `right`: Expand
- `h`, `left`: Collapse, or go to the file
- `alt-c`: Match case
- `alt-w`: Match whole words
- `alt-r`: Regular expression
- `alt-i`: Include ignored files

## Search fields

- `enter`, `esc`: Go to the results
- `tab`, `down`: Next field
- `shift-tab`, `up`: Previous field
- `alt-c`: Match case
- `alt-w`: Match whole words
- `alt-r`: Regular expression
- `alt-i`: Include ignored files

## Terminal

- `shift-pageup`: Scroll back
- `shift-pagedown`: Scroll forward
