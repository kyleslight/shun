# Shun

Shun runs coding conversations in your terminal. The terminal interface and task service are written in Rust. npm installs the native executable for the package's operating system and architecture.

## Start

~~~sh
npm install -g @shunagent/shun
shun --version
shun
~~~

Open a directory with `shun ./project` or resume a conversation with `shun -r TASK_ID`. Inside Shun, type /help for commands. Use /attach followed by a file path to include an image or document. Ctrl+C stops the active turn and Ctrl+D detaches the terminal.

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
