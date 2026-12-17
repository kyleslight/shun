# Shun

Shun runs coding conversations in your terminal. The terminal interface and task service are written in Rust. npm installs the native executable for the package's operating system and architecture.

## Start

~~~sh
npm install -g @shunagent/shun
shun --version
shun
~~~

Open a directory with `shun ./project`. Use `shun -r` to browse conversations, `shun -c` to continue the latest one in the same workspace, or `shun --session TASK_ID` to reconnect directly.

Type `/` for suggestions or `/help` to search commands. Use `/attach` with a file path, `/paste` for a clipboard image, and `/images` to preview or remove attachments.

- Enter sends a message. Alt+Enter starts a new line.
- Ctrl+O toggles tool details. Scroll with the mouse or Page Up and Page Down.
- Ctrl+C stops the active turn or returns to a new conversation. Press twice on the welcome screen to exit.
- Ctrl+D detaches when the editor is empty. Active tasks keep running.

## Model connection

For a Chat Completions endpoint, set SHUN_API_KEY in the environment if required and run the following command with your server URL and model ID.

~~~sh
shun connect http://localhost:8080/v1 model-id
~~~

## Tasks

~~~sh
shun tasks --json
shun run "Summarize this project"
shun send --task TASK_ID --queue "Review the changes"
shun watch --task TASK_ID
shun stop --task TASK_ID
shun service status
~~~

Use shun service stop after active tasks finish to stop the local service.

[Website](https://shunagent.com) · [Issues](https://github.com/kyleslight/shun/issues)

MIT licensed.
