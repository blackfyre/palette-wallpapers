# G1 boss checklist

These sessions run at the desk, in your own account. Agents do not run them, because logging out, stopping cosmic-comp or cosmic-panel, and suspending end the agent harness. Each step is one action, with its undo and what to observe. Each session ends with the evidence-collection command. The test-plan step IDs are in brackets (`docs/g1/test-plan.md`).

| Session | Content | Time at the desk |
|---|---|---|
| [P0](#p0-preparation) | Fetch the branch and build the probe and candidates. An agent can do this. | 5 minutes, plus about 3 minutes of build time |
| [S1](#s1-sudo-reads) | Firmware versions and default kernel | 5 minutes |
| [S2](#s2-probe-at-the-desk) | Probe visual check, refresh timing, cable replug, lock baseline | 20 minutes |
| [S3](#s3-removed) | Partly run on 2026-12-21 (install, 5 managed logins, uninstall), then removed by the boss | done |
| [S4](#s4-candidate-2) | Candidate 2 in your session | about 35 minutes |

The times assume the builds exist. S4 needs two logins: one after the install and one after the uninstall.

General rules:

- Each session starts in a terminal in the repository: `cd ~/Projects/blackfyre/palette-wallpapers`. After every login, open a new terminal and run that `cd` again.
- `cosmic-randr mode … --test` applies the change on this system (phase-1 finding F1). Do not use `--test` as a dry run. The undo of every display change is `cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1 --transform normal`.
- Emergency undo for S4, if the session does not come back: press Ctrl+Alt+F2, log in on the text console, run `rm ~/.local/bin/cosmic-bg`, then run `sudo systemctl restart greetd`, and log in again at the greeter.

## P0. Preparation

No desktop change. An agent can run these steps before the sessions.

1. Fetch from GitHub: `git -C ~/Projects/blackfyre/palette-wallpapers fetch origin`
   - Undo: none needed.
2. Check out the spike at `origin/main`: `git -C ~/Projects/blackfyre/palette-wallpapers switch --detach origin/main`
   - Undo: `git -C ~/Projects/blackfyre/palette-wallpapers switch -`
3. Go to the repository: `cd ~/Projects/blackfyre/palette-wallpapers`
4. Build the probe: `(cd spikes/g1 && cargo build --release --locked -p g1-layer-probe)`
   - Undo: `rm -r spikes/g1/target`
   - Observe: `Finished` with no error.
5. Build both candidates: `spikes/g1/candidates/build.sh`
   - This clones cosmic-bg from GitHub and fetches crates.
   - Undo: `rm -r spikes/g1/target`
   - Observe: two SHA-256 lines, for `cosmic-bg-candidate1` and `cosmic-bg-candidate2`.

## S1. Sudo reads

5 minutes. Read-only.

1. Start the session record: `spikes/g1/scripts/g1-collect.sh start S1`
   - Undo: none needed.
2. Read the firmware versions [A.2]: `sudo dmesg | grep -iE 'xe .*(guc|huc|dmc|gsc)' | tee docs/g1/evidence/S1/firmware.txt`
   - Undo: none needed (read-only).
   - Observe: lines with GuC, HuC and DMC versions. If the output is empty, the log has rotated. Note it.
3. Read the default boot kernel [A.2]: `sudo grubby --default-kernel | tee docs/g1/evidence/S1/default-kernel.txt`
   - Undo: none needed (read-only).
   - Observe: if it is not `/boot/vmlinuz-7.3.8-200.fc44.x86_64`, the next reboot changes the version set.
4. Collect the evidence: `spikes/g1/scripts/g1-collect.sh end S1`

## S2. Probe at the desk

20 minutes. Stock cosmic-bg stays in place. The probe draws on `Layer::Bottom`, above the wallpaper and below windows. Each run stops by itself.

What the probe shows: a coloured gradient, a white border at the four screen edges, a yellow vertical bar that crosses the screen every 4 seconds, and a row of 24 squares near the top-left corner that count frames in binary.

1. Start the session record: `spikes/g1/scripts/g1-collect.sh start S2`
   - Undo: none needed.
2. Run the visual check [R6.1, finding F3]: `spikes/g1/scripts/g1-s2.sh visual`
   - Then switch to an empty workspace within 5 seconds, and watch DP-1 for 40 seconds.
   - Undo: none needed. The probe stops after 45 seconds. Ctrl+C stops it earlier.
   - Observe: is the pattern visible? Do the bar and the squares move? Is the white border visible on all four edges? A frozen pattern means that frame callbacks do not arrive on a visible surface either. Note what you see.
3. Run the refresh check [R6.6]: `spikes/g1/scripts/g1-s2.sh refresh`
   - Then switch to an empty workspace within 5 seconds, and watch DP-1 for 50 seconds.
   - The script sets DP-1 to 143.975 Hz after 15 seconds, and back to 59.973 Hz after 30 seconds.
   - Undo: `cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1 --transform normal`. The script also runs it when it ends.
   - Observe: the bar moves faster at 143.975 Hz if pacing follows the refresh rate. Note any black frame or flicker.
4. Start the cable check [R6.8]: `spikes/g1/scripts/g1-s2.sh replug`
   - Undo: none needed. The probe stops after 120 seconds.
5. Unplug the DP-1 cable from the monitor.
   - Undo: plug it back in.
6. Wait 10 seconds.
7. Plug the DP-1 cable back in.
   - Observe: the desktop returns at 3440 × 1440, 59.973 Hz, and the probe pattern returns until the 120 seconds end.
   - If the mode differs, run `cosmic-randr mode DP-1 3440 1440 --refresh 59.973 --scale 1 --transform normal`.
8. Run the lock baseline [R5.1]: `spikes/g1/scripts/g1-s2.sh lock`
   - The script locks the session after 5 seconds.
   - Undo: unlock with your password.
   - Observe: behind the lock screen, do you see the native wallpaper, the probe pattern, or neither? Note it.
9. Unlock the session with your password.
10. Collect the evidence: `spikes/g1/scripts/g1-collect.sh end S2`
    - Write your notes from steps 2, 3, 7 and 8 into `docs/g1/evidence/S2/notes.md`.

## S3. Removed

The boss removed S3 on 2026-12-21, after running the install, five logins with DP-1 managed, and the uninstall that morning. The results are in `docs/g1/test-plan.md`, section "Partial S3 result (2026-12-21)". Do not run the rest of S3. About half of the planned S3 and S4 checks re-tested established COSMIC behaviour, not our code. Without an upstream configuration hook, both candidates ship as a replacement cosmic-bg binary, so candidate 2 is the realistic delivery route. The descoped checks and the evidence that each G1 requirement now rests on are in `docs/g1/test-plan.md`, section "Scope decision of 2026-12-21".

## S4. Candidate 2

About 35 minutes, with two logins. Candidate 2 draws the GPU test pattern on cosmic-bg's own wallpaper surface. It replaces cosmic-bg in your sessions until you remove it.

Undo for the whole session: `rm ~/.local/bin/cosmic-bg && rm -r ~/.config/palette-wallpapers-g1`, then log out and log in again.

### Before the install

1. Start the session record: `spikes/g1/scripts/g1-collect.sh start S4`
   - Undo: none needed.
2. Record the stock keys [R3.1, R7.1]: `sha256sum ~/.config/cosmic/com.system76.CosmicBackground*/v1/* > docs/g1/evidence/S4/stock-keys-before.txt`
   - Undo: none needed (read-only).
3. Record the package state [R7.1]: `rpm -V cosmic-bg > docs/g1/evidence/S4/rpm-V-before.txt; echo "exit $?" >> docs/g1/evidence/S4/rpm-V-before.txt`
   - Undo: none needed (read-only).
4. Note the current wallpaper in COSMIC Settings > Desktop > Wallpaper, and the light or dark mode in COSMIC Settings > Appearance. You set both back in step 14.
   - Undo: none needed.

### Install and login

5. Install candidate 2 [P4, R7.2]: `install -D -m 0755 spikes/g1/target/candidates/cosmic-bg-candidate2 ~/.local/bin/cosmic-bg`
   - Undo: `rm ~/.local/bin/cosmic-bg`, then log out and log in.
6. Log out, then log in. This is the only login with the candidate.
   - Undo: none needed.
   - Observe: your normal wallpaper. The candidate starts in native mode.
7. Check the owner [R1, R7.2]: `cd ~/Projects/blackfyre/palette-wallpapers && spikes/g1/scripts/g1-login-check.sh S4-install`
   - Undo: none needed (read-only).
   - The script waits until 60 seconds after the login.
   - Observe: `processes=1 exe=~/.local/bin/cosmic-bg` twice. Any other result: stop and use the session undo.

### Managed and native switch

8. Switch DP-1 to managed [R3.4]: `mkdir -p ~/.config/palette-wallpapers-g1 && echo DP-1 > ~/.config/palette-wallpapers-g1/managed`
   - Undo: `rm ~/.config/palette-wallpapers-g1/managed`
   - Observe: within 2 seconds, the test pattern replaces the wallpaper.
9. Switch DP-1 to native [R3.4]: `rm ~/.config/palette-wallpapers-g1/managed`
   - Undo: `echo DP-1 > ~/.config/palette-wallpapers-g1/managed`
   - Observe: within 2 seconds, your wallpaper returns.
10. Switch DP-1 to managed again: `echo DP-1 > ~/.config/palette-wallpapers-g1/managed`
    - Undo: `rm ~/.config/palette-wallpapers-g1/managed`
    - Observe: within 2 seconds, the test pattern replaces the wallpaper.

### Native settings while managed

11. In COSMIC Settings > Desktop > Wallpaper, choose a solid colour or a gradient [R3.2, R3.3].
    - Undo: set the wallpaper that you noted in step 4.
    - Observe: DP-1 keeps the test pattern.
12. In COSMIC Settings > Appearance, switch between light and dark [R3.2, R3.3].
    - Undo: switch back.
    - Observe: DP-1 keeps the test pattern.
13. Switch DP-1 to native [R3.4]: `rm ~/.config/palette-wallpapers-g1/managed`
    - Undo: `echo DP-1 > ~/.config/palette-wallpapers-g1/managed`
    - Observe: DP-1 shows the colour or gradient from step 11 in the mode from step 12, not the wallpaper from before step 11.
14. Set the wallpaper and the light or dark mode back to what you noted in step 4.
    - Undo: none needed.
15. Switch DP-1 to managed again: `echo DP-1 > ~/.config/palette-wallpapers-g1/managed`
    - Undo: `rm ~/.config/palette-wallpapers-g1/managed`
    - Observe: within 2 seconds, the test pattern replaces the wallpaper.

### Lock

16. Lock the session [R5.2, R5.3]: `loginctl lock-session`
    - Undo: unlock with your password.
    - Observe: what shows behind the lock screen: your normal wallpaper, the test pattern, a still image of the pattern, or nothing. In S2, stock cosmic-bg showed your normal wallpaper there. Nothing may move behind the lock screen. Describe or photograph what you see.
    - Note the time of day when you lock. The agent uses it to find the lock in the candidate's `fps` events.
17. Wait 60 seconds.
    - Undo: none needed.
    - Observe (agent, from the evidence): whether the candidate stops redrawing while locked. Its `fps` events show `frames_last_second` per output. Values above 0 between the lock and the unlock mean that the candidate keeps redrawing a surface that is not visible.
18. Unlock with your password.
    - Undo: none needed.
    - Observe: the test pattern is back on DP-1.

### Suspend

19. Suspend [R5.4, R5.5, P8]: `systemctl suspend`
    - Undo: press a key to wake the machine.
20. Wait at least 2 minutes.
21. Press a key to wake the machine, and unlock if asked.
    - Observe: the bar continues from about where it stopped. There is no fast catch-up movement.

### Device loss

22. Inject a device loss [R1.7]: `echo device-lost > ~/.config/palette-wallpapers-g1/inject`
    - Undo: none needed. The candidate retries by itself.
    - Observe: your wallpaper appears within 2 seconds, and the test pattern returns about 5 seconds later.

### Uninstall

23. Remove candidate 2 [R7.3]: `rm ~/.local/bin/cosmic-bg && rm -r ~/.config/palette-wallpapers-g1`
    - Undo: repeat step 5.
24. Log out, then log in.
    - Undo: none needed.
    - Observe: your wallpaper on DP-1.
25. Check the owner [R7.3]: `cd ~/Projects/blackfyre/palette-wallpapers && spikes/g1/scripts/g1-login-check.sh S4-uninstalled`
    - Undo: none needed (read-only).
    - Observe: `processes=1 exe=/usr/bin/cosmic-bg` twice. The script's last line names `~/.local/bin/cosmic-bg`, the expected result after an install. After the uninstall, `/usr/bin/cosmic-bg` is correct.
26. Record the stock keys again [R7.3]: `sha256sum ~/.config/cosmic/com.system76.CosmicBackground*/v1/* > docs/g1/evidence/S4/stock-keys-after.txt`
    - Undo: none needed (read-only).
27. Record the package state again [R7.3]: `rpm -V cosmic-bg > docs/g1/evidence/S4/rpm-V-after.txt; echo "exit $?" >> docs/g1/evidence/S4/rpm-V-after.txt`
    - Undo: none needed (read-only).
28. Collect the evidence: `spikes/g1/scripts/g1-collect.sh end S4`
    - Write your notes into `docs/g1/evidence/S4/notes.md`, one line per step number.

After S4, ask an agent to commit `docs/g1/evidence/S4`, and to evaluate it against the test plan.
