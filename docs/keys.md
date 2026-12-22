# 단축키

`crates/app/src/input/keymap.rs`에서 만들어요. 고치면 `script/keys`를 실행하세요.

## Anywhere

- `ctrl-a h`, `cmd-k cmd-left`: Go to the pane on the left
- `ctrl-a j`, `cmd-k cmd-down`: Go to the pane below
- `ctrl-a k`, `cmd-k cmd-up`: Go to the pane above
- `ctrl-a l`, `cmd-k cmd-right`: Go to the pane on the right
- `ctrl-a z`, `cmd-k z`: Show only this pane, or bring the others back
- `ctrl-a m`: Hide this pane
- `ctrl-a >`: Widen this pane
- `ctrl-a <`: Narrow this pane
- `ctrl-a 1`: Show or hide the workspace list
- `ctrl-a 2`, `cmd-alt-b`: Show or hide the chat
- `ctrl-a 3`, `cmd-b`: Show or hide the panel
- `ctrl-a 4`: Show or hide the editor
- `ctrl-a t`, `` ctrl-` ``, `cmd-j`: Show or hide the terminal
- `ctrl-a e`, `cmd-E`: Project panel
- `ctrl-a g`, `ctrl-G`: Git panel
- `ctrl-a r`: Pull request panel
- `ctrl-a /`, `cmd-F`: Search the project
- `ctrl-a H`, `cmd-H`: Replace in the project
- `cmd-0`: Go to the panel
- `ctrl-cmd-i`: Go to the chat
- `ctrl-a p`, `cmd-p`: Find a file by name
- `ctrl-a :`, `cmd-P`, `f1`: Run a command by name
- `ctrl-a @`, `cmd-O`: Go to a symbol in the file
- `ctrl-a #`, `cmd-t`: Go to a symbol in the project
- `ctrl-a !`, `cmd-M`: Problems in the open files
- `ctrl-a o`, `cmd-o`: Open another workspace
- `ctrl-a n`, `cmd-alt-n`: New chat
- `ctrl-a N`, `cmd-N`: New workspace
- `ctrl-a X`, `shift-cmd-backspace`: Archive the workspace
- `ctrl-a u`: Bring back the workspace archived last
- `cmd-n`: New file
- `cmd-s`: Save
- `cmd-S`: Save under another name
- `cmd-alt-s`, `cmd-k s`: Save all files
- `cmd-w`: Close the file
- `cmd-alt-t`: Close the other files
- `cmd-k cmd-w`: Close all files
- `cmd-k u`: Close the saved files
- `cmd-T`: Reopen the file closed last
- `cmd-}`, `cmd-alt-right`: Next file
- `cmd-{`, `cmd-alt-left`: Previous file
- `ctrl-tab`, `ctrl-shift-tab`: Go back to the file shown before
- `cmd-\`: Split the editor to the right
- `cmd-k cmd-\`: Split the editor downwards
- `cmd-,`: Open the settings
- `ctrl-a c`: Comment on the selected lines
- `ctrl-a enter`: Put the comments in the chat input
- `ctrl-a C`: Discard the comments
- `ctrl-a ?`, `cmd-k cmd-s`: Show these shortcuts
- `ctrl-a q`, `cmd-W`: Quit
- `ctrl-a ctrl-a`: Send ctrl-a to the editor or terminal

## Editor

- `f12`: Go to the definition
- `cmd-k f12`: Open the definition to the side
- `cmd-f12`: Go to the implementation
- `cmd-k t`: Go to the type definition
- `shift-f12`, `alt-shift-f12`: Find the references
- `f2`: Rename the symbol
- `cmd-.`: Quick fix
- `alt-O`: Organize the imports
- `alt-F`: Format the file
- `cmd-k cmd-f`: Format the selection
- `cmd-k cmd-i`: Show the type and documentation
- `shift-cmd-space`: Show the parameters
- `ctrl-space`, `cmd-i`: Suggest completions
- `f8`: Next problem
- `shift-f8`: Previous problem
- `alt-f5`: Next change
- `alt-shift-f5`: Previous change
- `cmd-k g`: Go to a line
- `ctrl--`: Go back
- `ctrl-_`: Go forward
- `cmd-|`: Go to the matching bracket
- `cmd-f`: Find
- `cmd-g`, `f3`: Find the next
- `cmd-G`, `shift-f3`: Find the previous
- `cmd-alt-f`: Replace
- `cmd-d`: Select the word, then also its next occurrence
- `cmd-L`, `cmd-f2`: Select every occurrence
- `cmd-alt-down`: Add a cursor below
- `cmd-alt-up`: Add a cursor above
- `ctrl-shift-cmd-right`: Expand the selection
- `ctrl-shift-cmd-left`: Shrink the selection
- `cmd-a`: Select everything
- `cmd-l`: Select the line
- `cmd-c`: Copy the selection or line
- `cmd-x`: Cut the selection or line
- `cmd-z`: Undo
- `cmd-Z`, `cmd-y`: Redo
- `cmd-/`, `cmd-k cmd-c`, `cmd-k cmd-u`: Comment or uncomment
- `alt-down`: Move the line down
- `alt-up`: Move the line up
- `alt-shift-down`: Copy the line down
- `alt-shift-up`: Copy the line up
- `cmd-K`: Delete the line
- `cmd-enter`: New line below
- `cmd-shift-enter`: New line above
- `cmd-]`: Indent
- `cmd-[`: Outdent
- `cmd-k cmd-x`: Trim trailing whitespace
- `cmd-alt-[`: Fold
- `cmd-alt-]`: Unfold
- `cmd-k cmd-l`: Fold or unfold
- `cmd-k cmd-0`: Fold everything
- `cmd-k cmd-j`: Unfold everything
- `alt-z`: Wrap long lines or not
- `cmd-k enter`: Keep the previewed file open
- `cmd-alt-c`, `cmd-k p`: Copy the file's path
- `cmd-alt-C`: Copy the file's path in the project
- `cmd-alt-r`, `cmd-k r`: Show the file in Finder

## Workspace list

- `o`, `enter`: Open the workspace, or fold the project
- `n`: New workspace in this project
- `x`: Archive the workspace
- `u`, `cmd-z`: Bring back the workspace archived last

## Chat history

- `i`, `enter`: Write a message
- `tab`: Next chat
- `shift-tab`: Previous chat
- `n`: New chat
- `x`: Archive the chat
- `m`: Choose the model
- `t`: Choose how much it thinks
- `p`: Choose the permission mode
- `e`: Show more of the work: steps, then output
- `y`: Copy the last reply
- `cmd-c`: Copy the selection
- `ctrl-c`: Stop the agent
- `esc`: Stop the agent while it works

## Chat input

- `enter`, `cmd-enter`: Send
- `alt-enter`, `shift-enter`, `ctrl-j`: New line
- `shift-tab`: Next permission mode
- `tab`: Answer the permission request
- `esc`: Stop the agent while it works, or back to the history
- `cmd-c`: Copy the selection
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

- `o`, `enter`, `cmd-down`: Open the file, or fold the directory
- `space`: Preview the file
- `l`, `right`: Expand
- `h`, `left`: Collapse, or go to the parent
- `a`: New file, or directory with a / at the end
- `r`, `f2`: Rename or move
- `d`, `cmd-backspace`: Move to the trash
- `y`, `cmd-alt-c`, `cmd-alt-C`: Copy the path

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

- `enter`, `cmd-enter`: Commit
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
- `r`: Replace in the line or file
- `R`, `cmd-alt-enter`: Replace in every file found
- `l`, `right`: Expand
- `h`, `left`: Collapse, or go to the file
- `alt-c`, `cmd-alt-c`: Match case
- `alt-w`, `cmd-alt-w`: Match whole words
- `alt-r`, `cmd-alt-r`: Regular expression
- `alt-i`: Include ignored files

## Search fields

- `enter`, `esc`: Go to the results
- `cmd-alt-enter`: Replace in every file found
- `tab`, `down`: Next field
- `shift-tab`, `up`: Previous field
- `alt-c`, `cmd-alt-c`: Match case
- `alt-w`, `cmd-alt-w`: Match whole words
- `alt-r`, `cmd-alt-r`: Regular expression
- `alt-i`: Include ignored files

## Terminal

- `cmd-k`: Clear
- `shift-pageup`: Scroll back
- `shift-pagedown`: Scroll forward
