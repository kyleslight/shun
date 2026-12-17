# Rust tool packages

The first Rust package profile provides one isolated UTF-8 text tool per package.
Shun Desktop and the terminal discover it from the installed package directory.
Shun renders bundled workspaces through its desktop UI. This profile does not
load third-party native libraries, scripts, UI panels or background workers.

## Build and test

Plugin authors need a Rust compiler and the wasm32-unknown-unknown target.
Running an installed tool needs neither.

```sh
rustup target add wasm32-unknown-unknown
shun plugin init example-upper example
shun plugin test example-upper 'Hello'
shun plugin check example-upper
shun plugin pack example-upper example-upper-0.1.0.shunplugin
shun plugin install example-upper-0.1.0.shunplugin
shun plugin list
shun plugin run example-upper 'Hello'
```

The scaffold contains lib.rs and manifest.json. Edit the source and replace
the example description, name and publisher before distribution. The tool
identifier is plugin_example_upper. It accepts one string field named input.
A new tool is available on the next registry read. Removing it withdraws
the tool. Use `shun plugin uninstall example-upper` to remove this example.

## Format and execution

A .shunplugin ZIP contains manifest.json and tool.wasm at the root. The
manifest uses schemaVersion 1 and a wasm object with abi shun-text-v1 and
entry tool.wasm. The ID is up to 48 lowercase ASCII letters, digits and
separating hyphens. Bundled IDs and the shun- prefix are reserved.
Use a semantic version. The publisher is the account handle. The permissions
array and contributes object must be empty. The package cannot declare a
distribution tier.

The module exports memory, buffer() returning an i32 offset, and run(i32)
returning an i32 length. The host writes the input to the buffer, passes
the byte count to run and reads the result from the same buffer. Each
call starts in a fresh instance. Both strings must fit in 65,536 bytes.
The module has no imports or start function. Limits are 4 MiB of module
bytes, 16 MiB of linear memory and 5 million fuel units per call.
Validation includes a trial call with the input Shun.

## Submit and retrieve

On macOS verify the publisher account in Settings. The device signs the
submission. Run `shun plugin publish example-upper-0.1.0.shunplugin` to
submit for review. Approval and catalog availability are separate steps.
Use a new version for each release.

For a reviewed version obtain the archive SHA-256 through a trusted channel.
The CLI checks that digest, ID, version, package contents and ABI before
writing a new download. Automatic catalog signature verification and
revocation checks are not yet available in this CLI. The publisher string
in a local archive alone does not authenticate the author.

```sh
shun plugin download example-upper 0.2.0 "$SHA256" example-upper-0.2.0.shunplugin
shun plugin update example-upper-0.2.0.shunplugin
```

Update requires a higher version and the same publisher field. Build and
pack only trusted source directories. Installation accepts compiled archives.
To exercise the complete local test without submitting to the public registry,
build the debug CLI and run
`node --experimental-strip-types --test scripts/native-plugin-package.test.mjs`.
