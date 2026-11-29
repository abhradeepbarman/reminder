# Reminder

A local desktop app for things you want to revisit. Reminders arrive by email until you mark them done.

## Features

- Items with title, description, link, notes and priority
- Remind tomorrow, in 3 or 7 days, on any date, or send now
- Everything due on a day arrives as one email
- When a reminder arrives: **Done**, **Pending** or **Remind again**
- Your own SMTP account; the password is kept in the OS keychain
- Lives in the system tray, so reminders fire with the window closed

## Install

```sh
sudo apt install ./src-tauri/target/release/bundle/deb/Reminder_0.1.0_amd64.deb
```

Open **Reminder** from the app menu, click ✉ and enter your SMTP details.
Gmail needs an [App Password](https://myaccount.google.com/apppasswords).

## Develop

Needs Node, pnpm, Rust and the [Tauri prerequisites](https://tauri.app/start/prerequisites/).

```sh
pnpm install
pnpm tauri dev                     # run
pnpm test && pnpm test:rust        # test
pnpm tauri build --bundles deb     # package
```
