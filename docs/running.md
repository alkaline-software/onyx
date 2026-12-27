# Running it

The dev build, the relaunch after a change, and the clean-up after a release.

```
cargo test -p onyx-core -p onyx-app
cargo build -p onyx-app && scripts/dev-app.sh
```

For an iPhone or an iPad, in a simulator (`rustup target add aarch64-apple-ios aarch64-apple-ios-sim` once):

```
cargo build -p onyx-app --target aarch64-apple-ios-sim && scripts/ios-app.sh "iPhone 17 Pro"
```

And on a device joined to the Mac, registered in the developer account and with Developer Mode on (`docs/ios.md`, One-time setup; `rustup target add aarch64-apple-ios` once). It takes the place of the store's copy there, with the person's vaults in it:

```
cargo build --profile ios -p onyx-app --target aarch64-apple-ios && scripts/ios-app.sh --device
```

One dev build at a time: two copies share `~/.alkaline/onyx` and both write what the window remembers. After a change to the app, build it and run `scripts/relaunch.sh` as the last command, without being asked; a change to documents alone needs no relaunch. Probe a change with a copy of its own first (`docs/probing.md`), never the copy the person is writing in. On the maintainer's Mac the vaults in Onyx's iCloud folder (`~/Library/Mobile Documents/iCloud~com~alkalinesoftware~onyx/Documents/`) are copies kept for testing: a probe may use and change them.
