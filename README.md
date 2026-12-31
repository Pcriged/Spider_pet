# Desktop spider

A jumping spider that lives on the Windows desktop. It acts out what an AI agent does there, shows how long jobs and agents are getting on, brings reminders, and otherwise gets up to things of its own.

It never clicks or types. The one thing it really moves is a notification pop-up, if you let it kick them.

To build it, install [Rust](https://rustup.rs) and run `cargo build --release`. Copy `spider.exe` and `spiderctl.exe` from `target/release` to a folder of their own, where the spider will keep its settings and what it learns.

Run `spider.exe`. Right-click its tray icon for the switches, starting with Windows, hiding and quitting. Tray choices are saved to `spider.json`; changes made over the API last until it quits.

## Commands

Run `spiderctl install` once. After that, in any terminal:

    charlotte "SOME PIG"                 weave words into a web
    spider write "back at 5" --for 2h    the same, taken down after a while
    charlotte "SOME PIG" --fast          or --slow, or --speed 5 (1 is normal)
    git branch --show-current | spider write    with no text, write and say take what is piped in
    spider clean                         roll the web into a ball and toss it
    spider say "hello"
    spider remind 20m "tea"              or: spider remind 09:00 "stand up"
    spider run cargo build --release     run anything and show it as a progress web
    spider progress "Backup" 40%         or: done, failed
    spider point "Save As" "Needs you"   call for attention at a window
    spider tap "Save as" --in Word       show where a button, link or text with that name is
    spider scroll down 5                 act out scrolling the window in front
    spider profile save sweet            keep this personality; load, back and new to try others
    spider cross                         stop! It comes to the pointer and crosses its front legs there
    spider treat                         let out a fly for what it just did, worth twice a petting
    spider check battery                 come and tell how the PC is doing; or cpu, gpu, memory, disk
    spider think off                     stop deciding for itself; forget: lose all it has learned
    spider drop | web | fly | wave | climb | hang | stalk off | start | quit
    spider --as helper wave              another spider
    spider help                          the rest

`install` puts two small files, `spider.cmd` and `charlotte.cmd`, in `%LOCALAPPDATA%\Microsoft\WindowsApps`, which Windows already searches. `spiderctl uninstall` removes them. Without them, use `spiderctl` from this folder.

Woven words use A-Z, 0-9 and common punctuation, up to 80 characters. They are safe from the mouse until finished, and then stay until you swipe through them, `clean` them up or `drop` them. The web hangs from the screen edges alone, so cutting those long threads brings it down. A letter keeps its shape until you cut that letter.

## Driving it from programs

    http://127.0.0.1:7748/                           HTTP: every command, with examples; POST them to /do
    inbox/anything.json                              files, for agents that can only reach this folder

Commands are JSON, one or a list. `?wait=1` on `/do` replies once it has been acted out. An inbox file disappears once acted out, and mistakes come back as `anything.error.txt`. Write it elsewhere first, then rename it in. `status.json` is refreshed every 20 seconds and after each file.

Add `"of": [width, height]` when coordinates come from a scaled screenshot. The API listens on this PC only and refuses web pages.

**Another spider:** add `"who": "name"` to any command. It drops in on first use, in its own colour, with a name tag, and leaves after 90 seconds with nothing to do. Up to five.

## Work

**Remote control.** Windows marks input that came from software, so the spider follows an agent's mouse and ignores yours. It does not hook the keyboard. It looks best sent ahead: `goto` with `?wait=1`, then the real click.

**Scrolling.** `scroll` sends it to the top edge of the window at `at` (or the one in front), where it hauls the page hand over hand: `down` for a positive number of notches, up for a negative one. It only acts; the page itself moves when something really scrolls it.

With `follow_scroll` on ("Help me scroll" in the tray), it does the same whenever you scroll: it jumps to the window under the pointer and hauls until you stop. It notices the mouse wheel, two fingers on a touchpad and one finger on a touch screen, not scroll bars or keys. For touch it reads where your fingers are, only to tell scrolling from pinches, taps and three-finger gestures; nothing is kept. Jobs, reminders, words being woven and fullscreen apps come first.

**Jobs.** `progress` weaves a web that fills as `value` goes from 0 to 1. Leave `value` out if nobody knows. `done` celebrates, `failed` drops dead.

    spider run cargo build --release

runs anything as usual and shows it. The first time it can only show that something is happening; after that it estimates from how long the last successful run took.

**Agents.** `spiderctl agent working|done|needs` is for hooks. Each project folder gets its own spider: it paces while the agent works, hops when it is done, and calls you over when it needs you. To connect Claude Code, merge `claude-code-hooks.json` into `~/.claude/settings.json`, with the path to your own `spiderctl.exe`.

**Calling you over.** `point` at a `window` (part of its title), a `box` or a spot (`at`). It waits there with the message. If you have been away for `point_web_after_secs`, it weaves a web across the screen with every strand leading there. It ends when you click inside, when the window closes, or on `point_done`. Send it before starting anything that blocks on the answer.

**Showing where something is.** `spider tap "Reply"`, or `{"do": "tap", "name": "Reply", "window": "Mail"}`, makes it run over to what is called that, tap on it three times and keep a foot on it for some seconds, or until your pointer is there. It points and never clicks, and stands beside small things rather than on them. The same command again within a minute goes to the next one.

What is called just that comes before what only has it in its name, and things to click before mere text. It only goes to what can be seen: not to what is scrolled away or behind another window. Without `--in` it looks through all windows, front to back, and takes the best match; a terminal in front is left out, since that is where you typed it. `--in` takes part of a window's title and is surer. It says so when there is nothing to be found. For an agent the reply holds `nth`, `of` and the `box` on the screen, or an `error`, which makes "click this one" possible without a screenshot.

It finds what a program tells screen readers, so not what games and some others paint themselves. Windows does the comparing: the spider hands it the name you gave, gets places back, and never learns what anything else is called. It looks for three seconds at most, on a thread of its own, and needs "Look where it steps". It never does this by itself, and it learns nothing from it.

**Reminders.** `remind` with `in_mins` or `when` ("2026-12-25 09:00"), or edit `reminders.json`. It waits for you if you are away or in a fullscreen app.

**The PC.** It sweats when the CPU or graphics card has been over 85% busy for 12 seconds, tires at 20% battery, and hauls a sack when the disk is nearly full. This goes by load, not temperature. `feel` shows each one for 30 seconds.

It also comes over by itself now and then to tell you one thing: processor, graphics card, memory, battery or disk space. Whether, when and which is its own choice, so pet it or `spider treat` for the ones you want and put it elsewhere for the ones you don't. It waits at least five minutes between two of them and half an hour before it repeats one that has hardly changed, and keeps quiet while the microphone or camera is in use. `spider check`, or `spider check battery`, asks for one. The warnings at 20% battery and for a nearly full disk are not its choice and always come. Turning off "health" stops all of it.

**Its looks.** `spider design`, or "Change its looks..." in the tray menu, opens a page in your browser with a preview. It covers colours, markings, a hat, its build and its size, with a few looks to start from. "Put it on" dresses the spider at once and keeps it in `spider.json` under `style`; until then nothing changes. The spider serves the page itself, to this PC only, and other web pages cannot use it. Helpers keep their own plain looks. Programs can do the same: see `looks` in `GET /`.

**Personalities.** Save a spider you like, try out another, and go back:

    spider profile save sweet            keep it as it is now
    spider profile new                   start over with nothing but instincts, and see what becomes of it
    spider profile load sweet            be that one again
    spider profile back                  undo the last load or new, one step at a time
    spider profile                       what there is, and when it was saved

A personality is what it has learned and what it looks like. Settings, reminders and whose notifications to leave alone are yours rather than the spider's, so they stay. Loading takes effect at once. From then on it learns further from where that one was, and the saved copy stays as it was until you save under that name again.

Nothing is lost by trying: before it becomes another one, and when you save over a name, it keeps the one before by itself as `auto-1`, `auto-2` and so on, which load like any other. It holds on to the latest 30 and to all the ones on the way back, the very first included. "Personality" in the tray menu loads and goes back too. Each is one file in `profiles`, so you can copy one to another PC or give it away; it holds numbers about where and when things went well, and no names, titles or text. `spider forget` leaves the saved ones alone.

**Notifications.** With `kick_notifications` on, it boots each pop-up off the screen after about four seconds. They stay in the notification centre. One you reach for with the mouse is left alone, one you get to within about a second of the kick comes back, and so does one that is still waiting for an answer.

It learns whose to leave alone. Reach for an app's pop-up once and it stops kicking that app's; ignore about four in a row (six or seven for one you always go for) and it starts again. Going for the close button counts as not wanting it. Pop-ups that came while you were away or in a fullscreen app, or with the pointer already there, teach it nothing. `spider popups` lists what it has learned, which is kept in `popups.json`: the name of each app and some counts, never what a notification says. This needs `look`; without it, every pop-up is kicked. `spider forget` clears this too.

**Spelling.** When you pause while typing, it may run over to a word with a red squiggle under it, tap on it three times and get out of the text again. It only points; it never changes anything. One word at a time: the next one once you have fixed that, and a little hop when the box is clean. It keeps out of it during calls (while the microphone or camera is in use), in fullscreen apps, and where you have just put it down.

It learns whether you care. Fixing a word it tapped on counts in its favour, leaving it for 40 seconds or sending it as it is counts against, and it keeps programs apart, so it can come to help a lot with mail and seldom with chat. If you never fix any, it all but stops. A word you leave, such as a name, it lets be in that program until it is restarted. It cannot tell which word that is, only how long it looks on the screen, so now and then it will spare another one of the same length; "Add to dictionary" in the program itself settles a name for good.

**Ctrl+Alt+S** makes it go right away, whatever it feels like and also during calls. Press it again for the next word; it goes through them in reading order, including those it had learned to let be. A hop means there are no squiggles, which is not quite the same as no mistakes: browsers do not always check text that was pasted in. Fixing the word or petting it afterwards counts in its favour, and leaving the word counts for nothing, since you asked. It works with "Tap on misspelled words" turned off as well, if you only want it to come when called. Change the keys with `tap_key` in `spider.json` and start it again; `""` is for none. It says so when another program already uses them. Where AltGr+S writes a letter, as on a Polish keyboard, pick other ones, since Windows takes AltGr for Ctrl+Alt. Windows tells the spider about this one combination only.

This works where the program marks misspelled words for screen readers, and asks for nothing but where those marks are, never for the text. Password boxes are not looked at. It has been tried in Word, in Claude's desktop app, and in Edge and Chrome in plain text boxes and in the kind web mail and chat use. Programs that keep their squiggles to themselves get no taps. It takes 5 to 20 ms after a pause, up to 130 ms in a very long text, on a thread of its own. "Tap on misspelled words" in the tray, or `tap_typos` in `spider.json`, turns it off; it needs "Look where it steps" and "Think for itself". `words` under `brain` in `status.json` counts the fixed and the left ones.

## Its own mind

When nobody needs it, a small neural network decides what it does next. Every few seconds, and at once when you start typing or clicking near it, switch programs or rush at it with the mouse, it weighs some 40 ideas: staying, waving, hopping, stalking, climbing, dangling from a title bar, rolling up its own web, telling you how the PC is doing, or going to one of about 14 places at a sneak, a stroll or a dash. About once a minute it also wonders whether to tell you to stop.

It learns from you:

| You | It takes that as |
| --- | --- |
| Stroke it: rub the pointer back and forth over it | +1, at most every 20 seconds |
| `spider treat`: a fly to hunt | +2, for what it did before you turned to the terminal |
| Pick it up and put it elsewhere | -0.35, it was in the way |
| Hide it, quit it or switch off its thinking in the tray | -1.5 |
| Break a web soon after it was finished | up to -0.15, less the longer it was up, nothing at 2 minutes; only for having spun it |
| Leave a web up | from nothing at 2 minutes to +0.1 at 5, and no more after that; only for having spun it |
| Fix a word it tapped on | +0.4, only for having tapped on it |
| Leave that word, or send it as it is | -0.25, only for having tapped on it |

What it was doing at the time gets most of the credit or blame, and what it did before that less, halving every 9 seconds. You can also train it: ask for a trick with `spider wave`, `hop`, `cross`, `climb`, `hang`, `check`, `clean` or `web`, and how you take it counts as if it had thought of that itself. If you do nothing, asking means nothing. Whatever it starts while your hand is already on its way does not count. Clicking it, a plain `spider fly`, quitting it over the API and shutting down the PC mean nothing.

**Stop!** `spider cross` makes it run up to the pointer and cross its front legs there, twice, for three seconds. (`spider stop` is something else: that makes it drop whatever it is doing.) It stays just short of the pointer and does not take your clicks. Until you have rewarded it for this at least once it hardly ever does it by itself. From then on it does, about once an hour after one petting and twice after three, going by how long you have been at it, how you scroll, click and point, the time of day, and, for what it did of its own accord, the program in front. What it learns on request holds for every program, since you had just turned to a terminal for that. It never does it while you type or drag something, in calls, in a fullscreen app, or in the 15 seconds after you put it down somewhere. After each time you ignore it or move it away it waits twice as long, from a quarter of an hour up to four; petting it for one starts that over. `stops` under `brain` in `status.json` counts how often you responded and how often you let it pass.

**Typos and buttons.** While something is misspelled in the box you are writing in, it also notices which button your pointer rests on, and may run over and cross its legs there: stop! Nothing tells it that Send matters. If you then put a word right, that counts for +0.4; if you press the button all the same, or send it with a key, for -0.25; and petting, treating and moving it count as ever. It keeps every button in every program apart, so it can come to stop you in mail and leave you alone in chat. It tries a button it does not know only some of the time, to find out. **Ctrl+Alt+X** makes it do this right where you are, to teach it, which a terminal cannot, since you would have to leave the button for that. Reward it and it will do more of it there; going on anyway counts for nothing, since you asked. Away from a button, or with nothing misspelled, that is the same as `spider cross`. Change the keys with `stop_key` in `spider.json`. It never blocks a click. It cannot help if you send with Enter or are quicker than it is, and needs "Tap on misspelled words", "Look where it steps" and "Think for itself", and a program that shows its squiggles and names its buttons. `warnings` under `brain` in `status.json` counts how often you heeded it and how often not.

**What it knows.** How busy you are with keys, mouse, clicks and scrolling, and how long since; what is where: the text cursor, the text box in use, the pointer, your last click, windows and screen edges; its web, whether that is torn or lies across your work, and how long since you came back or tore one; the time of day; whether the microphone or camera is in use; which program is in front, as a number that does not give its name; and for the spots it likes best, what is there: text box, text, button, list, picture, title bar, empty space or desktop. In the box you are typing in, also where the squiggles under misspelled words are. While one of those is there, also which button the pointer is on: its name is made into a number at once and then dropped, and that number only picks one of a few dozen places in its memory. Apart from that it never asks for names, titles, contents or keys, and nothing leaves this PC. (`spider tap` finds things by name, but there Windows compares them and only gives back places.)

**What it remembers of the last hours.** Its last four choices, how long ago they were and how you took them; how often it did what it is considering in the last ten minutes or so, and how that went then and today; how often it was petted and moved over both spans, and how many things it did since you last responded; and where it was petted or moved from, near where it is and near where it would go. So it can tire of a trick that gets it nothing, or stay off a spot you cleared. This fades by itself and is kept across restarts in `brain.bin`; `lately` in `status.json` shows the four.

**What that costs.** Thinking takes around 20 microseconds a second. Looking happens on a thread of its own, 10 to 80 ms per decision. Browsers keep some extra bookkeeping from the first look on: up to a millisecond a frame on a busy page, and 30% more work on one that rewrites thousands of elements at once. "Look where it steps" in the tray turns looking off; it then goes by windows and, where a program shows it, the text cursor.

**Growing up.** It hatches with instincts raised on simulated people, so it already clears off when you type at its feet. Its own experience counts for as much after some four hours of company. It does not think or learn while you are away, in a fullscreen app, or while it works. `brain.bin` holds what it learned; `spider forget` starts over for good (`spider profile new` keeps a way back), and `status.json` shows its last idea under `brain`. New things for it to notice go at the end of `describe` in `wits.rs`; they have no effect until it learns something about them, and simulated people can only teach it what they know of, so not about a second screen. For instincts about them, raise it again; a brain from before then goes over its memories once more when it is loaded. If you change what an existing one means, raise `LAYOUT` in `brain.rs`, which makes it start over. To raise it, run `cargo run --release --example raise`, then build again. `raise tap` instead leaves the instincts as they are and only teaches what to make of pointing out misspelled words, so a brain from before keeps all it had and simply gets that too; do the same for whatever is added next. `raise tell` does this for telling about the PC, and has to be followed by `raise tap`. `raise cross` comes after those and takes no time: whether you like being told to stop is nothing to be born with, so all it gets is some shyness about it. `raise warn` does that for buttons, last of all. After raising all of it, set `SAME_SINCE` in `brain.rs` to the new number of inputs. `raise check` reports how the instincts and learning do on people it never met.

**When to spin.** Webs are only for when nobody has touched the PC for `web_after_mins`. Then it weighs four places for one on each screen against leaving it, and if it would rather not, it thinks again a minute later. It goes by how long you have been gone, the time of day, the program in front, where on which screen the web would be, what it would hang from and lie across, and how its last few fared. It learns about each screen separately. `spider web` gets you one on the screen it is on; words, progress webs and calls for attention stay on the main screen. The clock starts when the web is finished, and one you break before that counts as broken at once; moving or closing a window it hangs from breaks it too. If the spider takes it down itself, or you do with `drop` or `clean`, there is no penalty. `webs` under `brain` in `status.json` keeps count: how many ended, how many within 2 minutes or after 5, and the average, longest and last; `web_up_secs` is the age of the one that is up. Words, progress webs and calls for attention are not counted.

**Tidying.** It hatches with no strong views on tidiness. Pet it or `spider treat` after it rolls a web up, and it will do that more; move it for that, and it will leave them. Expect it to take ten webs or so. Apart from what it says about spinning, tearing a web means nothing by itself, but it notices, so it can learn what tends to follow. It never rolls up words, progress webs or a web that is calling you, and whatever it leaves still falls once you have been busy for 90 seconds.

## Play

- **Picking it up:** hold the left button (or a finger) on its body, carry it, let go. It lives there from then on, also after a restart, and stays put for three minutes before anything tempts it away (15 seconds if it thinks for itself). Work still comes first. On a window, its home moves with the window. Only its body catches the left button; other buttons, the wheel and software's clicks go through it. "Let me pick it up" in the tray turns this off. To give it back its corner, quit it and remove `home` from `spider.json`.
- **Webs:** after `web_after_mins` without input it may spin one in a gap between windows and screen edges. Drag the mouse through it, or move a window it hangs from: it stretches, then rips. Close the window and that side comes loose.
- **Windows:** it holds on to whatever window it stands on while that moves, and falls when it closes or is minimised, onto the next window below if there is one. Maximised windows count as background.
- **Stalking:** creeps after the mouse, freezes when it moves, pounces when it rests.
- **Climbing:** walks along the window in front, hangs below it, and falls when the window closes.
- **Title bars:** stands on them or dangles from them on a thread, on maximised windows too. It keeps off the minimise, maximise and close buttons, leaves at once if some turn up under it, and lets clicks through while it is over them.
- **Flies:** one comes in now and then. It gets hunted, or stuck in the web. `fly` lets one in now.

## Code

| File | Job |
| --- | --- |
| `mind.rs` | What it is doing: act queue, travel, idling, calling for attention |
| `wits.rs`, `brain.rs` | What it notices and could do, as numbers; the neural network and its memory |
| `scout.rs` | What is at a spot, where typing goes, and where the squiggles are (Windows only) |
| `seeker.rs`, `finding.rs` | Finding something by its name for `tap` (Windows only), and which of them comes next |
| `spelling.rs` | Which misspelled words it has pointed out, and what became of them |
| `shortcut.rs` | Reads a key combination such as "Ctrl+Alt+S" |
| `nursery.rs`, `examples/raise.rs` | Simulated people, and raising the instincts in `instincts.bin` on them |
| `antics.rs`, `duties.rs` | Tricks, and useful work |
| `carry.rs`, `handle.rs` | Being picked up and put down; the invisible patch a person takes hold of (Windows only) |
| `hunt.rs`, `fly.rs`, `web.rs` | Stalking, flies, webs and their thread physics |
| `scenery.rs` | The windows on screen as footing, landing places and anchors |
| `touch.rs`, `digitizer.rs` | What fingers are doing; reading touchpads and touch screens (Windows only) |
| `lettering.rs` | Letters as strokes a spider can walk |
| `ball.rs` | A rolled-up web in flight |
| `body.rs`, `draw.rs` | Legs and poses, painting |
| `watcher.rs` | Software's input to acts; whether a person is there |
| `api.rs`, `reminders.rs`, `config.rs` | HTTP and inbox, messages, settings |
| `windows_app.rs`, `machine.rs`, `overlay.rs` | Windows only: main loop, the PC's state, transparent windows |
| `bin/spiderctl.rs` | Command line |

`cargo build --release` builds both programs. `cargo test` and `cargo run --example film_strip` (preview PNGs in /tmp) also work off Windows.

## License

MIT, see [LICENSE](LICENSE).
