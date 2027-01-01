# Prior art — shipped camera + voice agents, mobile agent chat, and paper-to-plan tools

Date: 2027-01-01 · Role: industry prior-art researcher · **Design/research only**; no product code,
contracts, tests or existing docs changed.

**Evidence rule.** `VERIFIED` means an official help page, release note, developer doc or named
review linked below, checked on 2027-01-01. `INFERENCE` / `Scarpa read` is my opinion for Scarpa.
No product was hands-on tested here. Prices, plans, languages and rollouts change; “not documented”
means not found on the pages I checked, not proof that a private implementation lacks it.

## Bottom line

1. **The market ships two visual modes: explicit snapshot and continuous cloud video.** Snapshot
   (“Hey Meta, look and…”, Snap Share View, Apple's Camera question, Codex Appshot) is cheaper and
   more honest; continuous live video (GPT-Live-1.2, Gemini Live, Meta Live AI, Alexa Visual input)
   is more conversational but samples heavily and loses detail. Scarpa's “camera is always the
   sensor, agent sees selected moments” is a third mode almost nobody ships — and it fits the
   constraints better than either extreme.
2. **No cloud live-video API surveyed gives deterministic audio-to-frame alignment.** GPT-Live
   samples and resizes frames, warns it may miss brief movement or misread small text, and sends
   at most eight sampled camera frames per delegation; Gemini Live accepts at most 1 FPS JPEG and
   says cross-modal ordering is not guaranteed; Microsoft documents answering from the wrong
   window if switching is fast. This is direct support for Scarpa's **local canonical timeline +
   event-selected frames**, not continuous video to a model.
3. **Mobile agent chat has a clear consensus.** One persistent thread/composer; dictation lands as
   an editable draft; a pending question or permission docks as a non-modal card; running swaps
   Send for Stop; **spoken “yes” never approves a consequential action**; the desktop host owns
   files and credentials; spoken updates are short and visual details stay on screen. ChatGPT
   Voice, OpenCode Mobile, Codex Mobile, Cursor, Devin and Lovable are the closest references.
4. **AEC tools normalize “known dimension first, then correct”.** Magicplan and Polycam make the
   user place a known measurement before a traced plan is trusted; Matterport/Canvas expose
   accuracy limits; Maket says its output is conceptual and does not verify measurements/scale;
   Bluebeam's MCP deliberately keeps linework and shapes away from the LLM and leaves measurement
   in its own tools. Scarpa's “agent names/proposes; kernel measures/computes” is an extreme
   version of an established AEC boundary.
5. **The unclaimed intersection:** local-first desktop plan authority + phone camera that talks +
   deterministic paper-measure provenance + provider-agnostic general tool agent. Codex/OpenCode
   have local-host mobile agents but no paper/camera/plan; ChatGPT/Gemini/Meta have voice-vision
   but cloud-only and no plan authority; AEC tools capture/calibrate but are vertical SaaS, not a
   general voice agent. Treat this as a hypothesis from this survey, not a patent-style claim.

## 1. Live voice + vision assistants

All rows are `VERIFIED` as described; the last column is `Scarpa read` (inference).

| Product | What ships now | Media, timing and context | Privacy, cost, cloud | Scarpa read: borrow / avoid |
|---|---|---|---|---|
| **ChatGPT Voice + live video** (OpenAI) | GPT-Live-1.2 (18 Dec 2026) is default voice for Plus/Pro/Business/Enterprise; live video and screen share on ChatGPT iOS/Android for paid plans; Free/Go get GPT-Live-1.2 Quip audio only; not in Voice on web/desktop/Codex/calls with Dots. [Launch](https://openai.com/index/introducing-gpt-live-1-2) · [Voice help](https://help.openai.com/en/articles/20001274-chatgpt-voice) | Full-duplex audio+video: listens, speaks and sees concurrently. GPT-Live samples/resizes incoming frames and may miss brief movements or small text; earlier images stay in conversation; delegation to a backend model can carry up to 8 sampled camera frames. [API model](https://developers.openai.com/api/docs/models/gpt-live-1.2) · [Video guide](https://developers.openai.com/api/docs/guides/voice-webrtc.md) · [Delegation](https://developers.openai.com/api/docs/guides/live-delegation.md) | Cloud; camera only active when live video is turned on. API session is $0.05/min audio or $0.07/min with video, backend usage extra. Audio clips kept 30 days; live-video retention is not clearly specified in the help page. [Voice help](https://help.openai.com/en/articles/20001274-chatgpt-voice) | **Borrow:** explicit camera-on, full-duplex barge-in, “voice front-end delegates to backend/tools”. **Avoid:** continuous cloud video as the sensor; opaque frame sampling/stale images; paid-plan gating. |
| **Gemini Live + Guided Vision** (Google; Project Astra is the research umbrella) | Live on Android/iOS with camera and screen share; Guided Vision (Android, Oct 2026) gives spoken reframing cues; Project Astra spans phones and prototype glasses. [Live help](https://support.google.com/gemini/answer/15274899) · [Guided Vision](https://support.google.com/gemini/answer/18365638) · [Astra](https://deepmind.google/models/project-astra) | Camera turns off when Live is held, app is left or screen locks; leaving/locking does **not** auto-resume camera, but continuing after Hold **does** auto-turn it back on. API sends individual JPEGs at max 1 FPS; ordering across audio/video/text is not guaranteed. [Live help](https://support.google.com/gemini/answer/15274899) · [API ref](https://ai.google.dev/api/live) | Cloud; Gemini app updates rolling out free on Android/iOS. If History is on, Live audio, transcripts and mobile video/screenshares save to Gemini History; audio/video not used for training by default (opt-in); freezing the mic does not stop camera/screen share. [Privacy hub](https://support.google.com/gemini/answer/13594961) · [Dec 2026 update](https://blog.google/innovation-and-ai/products/gemini-app/new-gemini-live-agent) | **Borrow:** auto-off on leave/lock, barge-in, reframe guidance, accessibility. **Avoid:** auto camera-on after Hold; full-screen share default; history-on default retention; treating 1 FPS as sensing. |
| **Apple Siri AI / Visual Intelligence** | Siri AI is **beta** on iOS 27+, Apple Intelligence iPhones 15 Pro/16+, English first; not initially in EU; Camera has a Siri mode using Visual Intelligence. [Camera help](https://support.apple.com/guide/iphone/siri-ai-use-siri-mode-in-camera-iphu1x9m94ybz8j/27/ios/27) | Explicit ask about what is in the frame; follow-up by swiping down on Siri's answer; no documented continuous video session. Visual Intelligence uses Private Cloud Compute or Private Information Retrieval; Google Search or the ChatGPT extension sends the image to that third party. [Privacy](https://www.apple.com/legal/privacy/data/en/ask-siri-dictation) | On-device/PCC where possible; third-party handoffs disclosed; region/language beta limits and daily caps. | **Borrow:** explicit question about a frame, per-provider disclosure, honest regional/beta limits. **Avoid:** tap-heavy field interaction; ecosystem lock-in as a dependency. |
| **Amazon Alexa+ Visual input** (Echo Show) | Alexa+ ($19.99/mo or included with Prime) on compatible Echo Show; Echo Show 16 has a 13 MP wide camera ($499.99). “Visual input” gives Alexa continuous visual awareness during conversation and remembers visual context for follow-ups. [Alexa+ price](https://www.aboutamazon.com/news/devices/alexa-plus-available-free-prime-members-us) · [Echo Show 16](https://www.aboutamazon.com/news/devices/echo-show-16-smart-display) · [Camera settings](https://www.amazon.com/gp/help/customer/display.html?nodeId=TNbkumeinxKMvIRvJ0) | User says “Alexa, look…” and Alexa retains visual context to answer later questions (“which of these shoes…”). On supported Echo Show, camera images and related data go to the cloud for these requests; presence detection can be on-device. [Device FAQ](https://www.amazon.com/gp/help/customer/display.html?nodeId=201602230) | Cloud for visual requests; physical mic/camera disable button and visual indicator; chat history visible across profiles on Echo Show by default unless disabled. [Echo privacy](https://www.aboutamazon.com/news/devices/echo-show-16-smart-display) · [Alexa+ privacy](https://www.amazon.com/alexa/discover/alexaplus-trust-and-privacy) | **Borrow:** “look” as an explicit intent, physical kill switch, far-field hands-free ergonomics. **Avoid:** always-in-conversation camera, cross-conversation visual memory, cloud images, shared household history defaults. |
| **Meta Ray-Ban Display / Ray-Ban Meta** | Meta AI on glasses: “Hey Meta, look and…” sends a **photo** to Meta's cloud for an audio answer (English US/Canada/Australia); Live AI keeps camera+mic active in a session, LED on, pause turns both off; limited English US/Canada rollout. Display starts at $799 with a private 600×600 lens. [Look feature](https://www.meta.com/help/smart-glasses/articles/voice-controls/ask-meta-ai-about-what-you-see-ray-ban-meta-smart-glasses) · [Live AI](https://www.meta.com/help/smart-glasses/articles/ray-ban-meta/live-ai-ray-ban-meta-glasses) · [Display](https://www.meta.com/ai-glasses/what-you-actually-see-in-ray-ban-meta-display) | Snapshot request, or continuous session interrupted by “Stop” or a new question. Visual data from AI experiences is stored and may train models unless the user turns storage off; faces/plates are automatically blurred in answers. [Data help](https://www.meta.com/help/ai-glasses/1381548946634724) · [Privacy](https://www.meta.com/ai-glasses/privacy) | Cloud AI. $799+ hardware; no stated per-query fee. Meta says it fixed a bug where some glasses recorded audio without the wake phrase. [Ars Technica, Oct 2026](https://arstechnica.com/gadgets/2026/10/ray-ban-meta-smart-glasses-found-recording-audio-without-wearers-consent) | **Borrow:** snapshot “look and…” mode, persistent LED, pause = camera+mic off, private display. **Avoid:** default live AI for long paper work, visual-data retention/training defaults, reliance on wake-word privacy; blur alone is not a privacy model. |
| **Snap SPECS** | Shipping since 3 Dec 2026 at $2,195 in the US; Ask SPECS is the assistant; by default it does not record audio or access cameras. `Share View` requires camera icon + confirmation; LED flashes while camera is used, even though it is not recording. [Ask SPECS](https://support.specs.com/hc/en-us/articles/56276959213588-Ask-SPECS-AI-assistant) · [Shipping](https://investor.snap.com/news/news-details/2026/SPECS-AR-Glasses-Begin-Shipping-A-New-Kind-of-Computing-Has-Arrived/default.aspx) | Explicit Share View per question, then camera-assisted answer; separate processors mean Lenses do not automatically get raw camera/sensor data. SPECS Intelligence (Sep 2026) is a cross-device anticipatory layer. [Privacy policy](https://values.snap.com/specs/supplemental-privacy-policy) | Cloud optional for captures; privacy LED and per-Lens permission. Very expensive, limited inventory and gesture/palm UI. | **Borrow:** per-view confirm + LED + least-privilege data access. **Avoid:** $2k dedicated hardware and gesture-first UI for a drafting workflow. |
| **XREAL AURA** | First wired Android XR glasses, launched 28 Oct 2026 with a compute puck; Gemini works across apps/surroundings; “Share your view” lets Gemini highlight what to focus on; white privacy LED when camera is active or Gemini runs. [Google launch](https://blog.google/products-and-platforms/platforms/android/xreal-aura) · [Hardware](https://tutorials.xreal.com/docs/aura/introducing-aura/hardware-overview) | Voice + explicit view sharing; agent can overlay a highlight in the room or on a screen. Wired glasses + puck; runs Android XR apps rather than the desktop app. | Android XR/Google cloud; LED indicator; sold in select markets. | **Borrow:** “share view, then agent highlights the region” as a future overlay idea; explicit permission. **Avoid:** wired puck/glasses complexity for Scarpa now. |
| **Rokid Glasses** | Phone-tethered AI glasses with camera/display; reviewers measured 210 mAh battery at roughly 3.5–4 h active use (advertised up to 8 h) and heavy phone-battery drain from the always-running companion app. [PhoneArena](https://www.phonearena.com/reviews/rokid-glasses-review_id7961) · [TrustedReviews](https://www.trustedreviews.com/reviews/rokid-glasses) | Phone does the AI work; some reviews report lost prior context and occasional crashes. [Testsieger](https://www.testsieger.de/testportal/rokid-glasses-im-test-augmented-reality-brille-mit-echtzeit-uebersetzung-und-freihand-navigation) | Cloud AI via phone; battery cost also lands on the phone. | **Borrow:** treat the phone's battery as a first-class budget; selected frames only. **Avoid:** “phone as always-on brain” for continuous video. |
| **Even Realities G2** | Camera-free display glasses; privacy-by-design with no image/video capture; AI via phone/cloud (Gemini/ChatGPT/Perplexity per WIRED); around two days of typical battery, but AI responses can take far too long. [WIRED](https://www.wired.com/review/even-realities-g2) · [Indian Express](https://indianexpress.com/article/technology/tech-reviews/even-realities-g2-review-10926792) · [Privacy center](https://www.evenrealities.com/privacy-center) | Voice → text on lens; no visual context because there is no camera. Raw audio processed in segments and deleted after transcription. | Cloud AI, camera-free hardware, display-only. | **Borrow:** camera-free privacy clarity and per-feature data-flow explanation. **Avoid:** display-only assistant; Scarpa needs vision, and slow cloud AI hurts the “camera just talks” loop. |
| **Rabbit r1 / OS3** | r1 rebirth (24 Dec 2026) rebuilt on OS3: one conversation/memory across web, chat, r1 and connected computers; local rabbit agent on Mac/Windows/Linux; **OS3 itself runs in the cloud** and supports BYOK across 12 providers; $199 first year, then $240/year. [Newsroom](https://www.rabbit.tech/newsroom/r1-rebirth) · [OS3 docs](https://www.rabbit.tech/support/article/rabbitos-3) · [Terms](https://www.rabbit.tech/terms-of-use) | Press/hold side button to talk; cloud orchestrator delegates to provider models and local nodes; initial LAM was slow (~5–6 s per step) and early reviews panned Vision mode/app connections. [Verge 2024](https://www.theverge.com/2024/5/2/24147159/rabbit-r1-review-ai-gadget) · [Tom's Guide](https://www.tomsguide.com/ai/i-just-tested-rabbit-r1s-next-generation-lam-is-this-what-the-company-actually-promised) · [Android Authority](https://www.androidauthority.com/rabbit-rl-real-world-review-3440725) | Cloud-first orchestration; BYOK; subscription; files on connected computers are read through Rabbit's servers per privacy policy. [Privacy](https://www.rabbit.tech/privacy-policy) | **Borrow:** provider choice and phone-as-remote-to-local-worker. **Avoid:** cloud orchestrator, subscription hardware, overpromised autonomy; “BYOK” is not local-first. |
| **Humane AI Pin** (post-mortem) | Launched at $699 + $24/mo; hold touchpad to talk, privacy light on, mic otherwise off (designer's account). [WIRED review](https://www.wired.com/review/humane-ai-pin) · [Designer](https://www.yanirnulman.com/humane) Reviews hit overheating, battery, slowness and a dim palm projector. Servers shut off 28 Feb 2025, effectively bricking devices; assets sold to HP for $116m. [Verge review](https://www.theverge.com/24126502/humane-ai-pin-review) · [Shutdown FAQ](https://support.humane.com/hc/en-us/articles/34243204841997-Ai-Pin-Consumers-FAQ) · [Reuters](https://www.reuters.com/markets/deals/ai-startup-humane-wind-down-wearable-pin-business-sell-assets-hp-2025-02-19) | Press-and-hold voice + cloud AI + laser palm display; not always listening. An ex-employee called it a “sobering lesson in hubris”; thermal limits and unfinished features shipped. [Business Insider](https://www.businessinsider.com/humane-early-employee-hardware-challenges-sobering-lesson-hubris-2026-12) | Cloud-only, subscription, wearable thermals/battery. Privacy light was good; it did not save the product. | **Borrow:** push-to-talk privacy light, no wake word, clear “mic off unless touched”. **Avoid:** dedicated hardware; cloud dependency that can brick the device; shipping demo-grade features. |
| **Microsoft Copilot Vision** | Licensed Copilot: share desktop screen or phone camera during a **voice** conversation; answers aloud with follow-ups. Official limits: voice-only, can't read videos/GIFs, no long-term recall, no action/manipulation, and **fast window switching may answer based on the wrong screen content**. [Use](https://support.microsoft.com/en-us/microsoft-365-copilot/use-vision-microsoft-365-copilot) · [How it works](https://support.microsoft.com/en-us/microsoft-365-copilot/how-vision-microsoft-365-works) | Shared content processed as a series of images, session-bound; audio/video temporarily stored 48 h for optional feedback; images not retained after session and not used for training. [Privacy](https://support.microsoft.com/en-us/microsoft-copilot/privacy-faq-for-microsoft-copilot) | Cloud, license required; typed vision path not documented. | **Borrow:** session-bound consent, explicit limitations, no long-term visual recall by default, disclosure. **Avoid:** voice-only/no typed fallback; wrong-frame risk from unpinned content; cloud/license gate. |
| **Perplexity** | Voice mode on web/Mac for Pro/Max; voice assistant in iOS/Android apps. The help pages checked do **not** document a camera or screen-view mode. [Voice web/Mac](https://www.perplexity.ai/help-center/en/articles/2026110501-how-to-use-voice-mode-on-the-web-and-mac-app) · [iOS](https://www.perplexity.ai/help-center/en/articles/11132456-how-to-use-the-perplexity-voice-assistant-for-ios.html) | Voice + search/actions; cloud. | Cloud subscription. | Not a model for visual deixis; confirms voice-first Q&A is commodity. Scarpa differentiates on paper/plan ground truth. |

**Cross-cutting observations (verified facts → inference).**

- **Snapshot vs continuous is a product choice, not a capability gap.** Meta's “look and…” sends
  one photo, while Meta Live AI streams continuously with the LED on. Snap requires an explicit
  Share View confirmation. Apple's Camera Siri mode is a question about a frame, not a live video
  call. Scarpa's default-on camera with event-selected frames borrows Snap/Apple's explicit “look”
  moment and Meta Live AI's hands-free flow — without uploading a continuous stream.
- **Barge-in is table stakes, but reliability is uneven.** OpenAI, Gemini, Meta, Claude, Cursor and
  Devin all support interruption. Reviews of Gemini Live report cutting in during pauses and
  asking too many follow-ups; community reports show self-interruption on smart speakers and
  GPT-Live-1.2 continuing untranscribed speech after an interruption. Scarpa should make local
  TTS stop and cancel synchronous before relying on a provider's barge-in. [Gemini reviews](https://usefulai.com/tools/gemini-live/reviews?theme=camera) · [Android Authority](https://www.androidauthority.com/google-home-gemini-live-talking-to-itself-fix-3710917) · [OpenAI community](https://community.openai.com/t/gpt-live-1-2-speaks-untranscribed-improvised-audio-when-the-caller-interrupts-a-verbatim-reading-gpt-live-1-1-does-not/1443785)
- **Privacy indicators are necessary, not sufficient.** Meta, XREAL and SPECS have camera LEDs;
  ChatGPT/Gemini/Copilot have session-scoped sharing UI; Alexa has a physical off switch. Yet Meta
  shipped an audio-capture bug without the wake phrase, and Alexa+ shares chat history across
  Echo Show profiles by default. Scarpa needs hard local truth (“track live?”), no silent resume,
  and an easy stop, not just a chip.
- **Cloud metering and hardware prices push toward local-first.** GPT-Live video is $0.07/min
  active = **$4.20/hour** by arithmetic (derived), before backend tokens; glasses cost $799–$2,195;
  Alexa+ is $19.99/mo; Humane bricked when its cloud ended. Scarpa's local desktop compute and
  user-supplied providers avoid a per-minute visual tax and a vendor kill switch.

## 2. Real-time API patterns: what developers can actually call

| Pattern | Transport / inputs | Turn-taking and barge-in | Timing and frame reality | Implication for Scarpa |
|---|---|---|---|---|
| **OpenAI GPT-Live API** (`v1/live/sessions`, `gpt-live-1.2`) | WebRTC audio + optional video; data-channel JSON; backend delegation to a Responses model/tools. [Model](https://developers.openai.com/api/docs/models/gpt-live-1.2) · [Guide](https://developers.openai.com/api/docs/guides/live) | Full-duplex; model decides when to speak/delegate; caller can turn camera on/off mid-call. | Server samples/resizes video; may miss brief movement/small text; up to 8 sampled frames per delegation; earlier images remain in history; "recent buffered frames" can be sent shortly after sharing stops. No fixed analysis FPS documented. [Video guide](https://developers.openai.com/api/docs/guides/voice-webrtc.md) · [Delegation](https://developers.openai.com/api/docs/guides/live-delegation.md) | Good for hands-free conversation and delegating to a tool-using backend. Do **not** make it the source of truth for which moment/frame the user meant. |
| **OpenAI Realtime API** (`gpt-realtime-2`) | WebRTC/WebSocket with ephemeral client secrets; images attach as content parts in user messages; text/audio/tools. [Conversations](https://developers.openai.com/api/docs/guides/realtime-conversations) | Server VAD or semantic VAD; `speech_started`/`speech_stopped`; interruption handling; semantic VAD can wait longer for natural turn ends. [VAD](https://developers.openai.com/api/docs/guides/realtime-vad) | Images are discrete attachments, not a rolling video timeline; API data controls default to 30-day abuse-monitoring logs unless ZDR-eligible. [Data controls](https://developers.openai.com/api/docs/guides/your-data) | Closer to Scarpa's "chosen frames + conversation" pattern than live video, but still a cloud speech loop; optional voice front-end at best. |
| **Google Gemini Live API** | WebSocket/WebRTC; 16 kHz PCM audio in, 24 kHz audio out, JPEG images at **max 1 FPS** (faster frames silently dropped); 640×360 suggested for camera. [Live interactions](https://aistudio.google.com/docs/live-api/live-interactions) · [Capabilities](https://ai.google.dev/gemini-api/docs/live-api/capabilities) | Auto VAD or manual `activityStart`/`activityEnd`; interruption event; client must discard its audio buffer when interrupted. [Best practices](https://aistudio.google.com/docs/live-api/best-practices) | "Different modalities … are handled as concurrent streams. The ordering across these streams is not guaranteed." [API ref](https://ai.google.dev/api/live) | Fine for live guidance; explicitly unsuitable as a timestamped measurement/evidence channel. |
| **Local event-clocked pattern (proposed for Scarpa)** | Phone captures audio + frames with one session timeline; ASR produces word timestamps; local resolver selects pre/post-roll frames around the spoken anchor; only selected frames go to the chosen agent provider (or none if local). | Local tap-to-talk / barge-in first; agent receives utterance text + candidates + provenance, not a stream. | Deterministic, testable, auditable; evicted/blurred/ambiguous moments are explicit states. | This is the gap the API market leaves open; matches `_addendum-av-sync.md` and the phone UX's “sync is invisible, provenance is visible”. |

**What the API docs prove about sync (important).**

- OpenAI's own guide says GPT-Live **samples and resizes** incoming frames and “may miss brief
  movements or misread small text.” Its delegation guide says up to eight sampled frames ride
  along per delegation, frames are not replayed in later delegations, and a recent buffered frame
  may be sampled again shortly after sharing stops. There is no API contract that says “the frame
  at the word *here*”. [Video guide](https://developers.openai.com/api/docs/guides/voice-webrtc.md) · [Delegation](https://developers.openai.com/api/docs/guides/live-delegation.md)
- Gemini's Live API caps video at **1 FPS** and drops excess frames silently; its reference states
  that ordering across audio, video and text streams is **not guaranteed**. At 12 local FPS, that
  would discard 11 of 12 frames; for paper drawing that is mostly fine, but for a pointing finger
  or a pencil stroke at the deictic moment it is not. [Live interactions](https://aistudio.google.com/docs/live-api/live-interactions) · [API ref](https://ai.google.dev/api/live)
- Microsoft's consumer docs independently describe the failure Scarpa must design out: switching
  windows too quickly while asking can make Copilot answer based on **wrong screen content**.
  Without a pinned frame/time and a provenance display, the user cannot tell which view was used.
  [Copilot Vision limits](https://support.microsoft.com/en-us/microsoft-365-copilot/how-vision-microsoft-365-works)
- At 1 FPS continuous upload, a 60-minute paper session sends 3,600 frames to the cloud (derived);
  at 12 local FPS the phone captures 43,200. Scarpa's “few hundred MB local ring + selected frames”
  is cheaper, more private and more accurate for the moments that matter. Buffer sizing and codec
  belong to the media memo; the prior-art evidence supports the **selection model**.

## 3. Voice-first coding and mobile agent chat

| Reference | Shipped behaviour (verified) | Approval / question pattern | Scarpa read |
|---|---|---|---|
| **ChatGPT Voice + Work (web/mobile)** | Voice can use plugins/connected apps and start Work tasks; on web/mobile, actions needing approval use on-screen controls and **“spoken approval is not supported”**; a task can continue in text after the call ends. [Agentic tools help](https://help.openai.com/en/articles/20001275-agentic-tools-in-chatgpt) · [Release notes](https://help.openai.com/en/articles/6825453-chatgpt-release-notes) | Explicit on-screen approval; voice starts/steers work; text continuation after hang-up. | Strong vendor confirmation of Scarpa's tap-only Accept and “voice starts work, screen commits”. |
| **OpenCode Mobile** | Connects to OpenCode on your computer; files stay on the computer; start/steer sessions, answer questions, approve requests, talk by voice; dictation fills a draft and “does not bypass your review or send automatically”; conversation mode has Armed → Listening → Confirming (yes/retry/edit) → Submitting → Waiting → Speaking. [Site](https://opencode.ai/mobile) · [Voice guide](https://getopencode.app/docs/guides/voice) · [GitHub](https://github.com/anomalyco/opencode-mobile) | Pending request shows “Needs your input” and docks in the composer; answered via `answer_question` or `reply_permission`, “never a steered message”. Pending requests also surface inside a voice call as a docked card, not a spoken yes/no. [voice.md](https://github.com/anomalyco/opencode-mobile/blob/dev/ios/docs/voice.md) | Closest interaction model to Scarpa's target: local host, minimal composer, explicit state, voice as an input. It lacks camera/paper. |
| **Claude voice mode** | All plans on mobile/desktop/web; text and voice in the same conversation; connected tools usable in voice; asks permission before using a connected tool; task giving (documents/slides/sheets) on paid plans while you keep talking. [Help](https://support.claude.com/en/articles/11101966-use-voice-mode) | Tool permission is a normal approval; mixed text/voice stays in one history. | Borrow “voice is not a separate conversation”; permission before tool use; keep typed channel available. |
| **Cursor voice chat** | Launched 6 Nov 2026; speech-to-speech voice agent (Grok Voice) handles talk, hands work to the coding agent in the same chat; continues talking while work runs; on iOS supports Siri/Live Activity; daily call limit and ~10 min silence hangup. [Docs](https://cursor.com/docs/agent/voice-chat) · [Changelog](https://cursor.com/changelog/voice-chat) | Voice agent can discuss diffs/progress and switch workers; phone release notes say spoken answers start with a ~30-word summary, offer depth, and avoid URLs, long paths, commit hashes and tool names. [Mobile notes](https://cursor.com/docs/release-notes/mobile) | Borrow: short spoken summary + detail on screen; voice delegates to the real agent, not the reverse; visible limits. |
| **Replit Agent / mobile** | Voice mode is **dictation only** into the chat box (up to 6 min, auto-stop after ~30 s silence or tab switch); review/edit before send; it does not read replies aloud; mobile app has voice input and Live Activities. [Voice](https://docs.replit.com/features/agent/voice-mode) · [Mobile](https://docs.replit.com/features/platforms/mobile-app) | Plan-before-build mode exists; user can ask it to wait for approval before implementing. [Agent overview](https://docs.replit.com/features/agent/overview) | Dictation-as-draft and “nothing sent automatically” are good defaults; voice-only output is not enough for field drafting. |
| **Devin Mobile + Voice** | Cloud sessions; phone can start, answer questions, approve blockers, review and merge PRs; Devin Voice live calls for walking/talking through work; typed message is sent when a call starts; mute/hold-to-talk/interrupt. [Mobile](https://devin.ai/mobile) · [Voice docs](https://docs.devin.ai/work-with-devin/voice-mode) | “Needs you” notifications and in-app approvals; the mobile page shows PR review and merge, not just a status ping. | Borrow: exception-based “needs you” queue and approvals; avoid turning the whole relationship into notifications/cloud sessions. |
| **Lovable** | Live voice conversation in Chats; typed/dictated/voice share one history; approval cards in chat; **“Nothing you say out loud approves an action.”** Voice call controls replace the prompt box, so you cannot type/dictate in that chat until the call ends; 4 h/day voice cap; browser Firefox unreliable; unavailable in EU-only-processing workspaces. [Chats](https://docs.lovable.dev/features/chats) · [Mobile](https://docs.lovable.dev/integrations/lovable-mobile-app) | Connector/tool changes need chat approval; MCP tools ask every use unless read-only; “Always allow all tools from this connection” is a standing permission. | Borrow: spoken words never approve actions; explicit approval cards. Avoid: replacing the composer during a call; broad “Always allow” for consequential plan edits; standing consent that is easy to forget. |
| **OpenAI Codex Mobile + Appshots** | Phone sends prompts, approvals, follow-ups; host does the work; “files, credentials, permissions and local setup stay on the machine”; approve cards show Approve / Always approve / Tell Codex what to do / Deny. Appshots attach the frontmost desktop window (screenshot + available text) as an attachment; on macOS, saying “Take a look at this” during voice with Screen context on takes an appshot. [Remote](https://developers.openai.com/codex/remote-connections) · [Mobile learn](https://learn.chatgpt.com/docs/mobile) · [Appshots](https://developers.openai.com/codex/appshots) · [Voice](https://developers.openai.com/codex/whats-new) | State bug reported: mobile thread shows “Thinking” while desktop is waiting for approval; approvals sometimes appear only on desktop/web. [Issue #27006](https://github.com/openai/codex/issues/27006) | Borrow: host owns files/keys; explicit approval cards; “take a look at this” as a current-window snapshot. Avoid: mobile claiming state before desktop confirms; too many “Always approve” affordances. |
| **Bolt** | Voice dictation only (reported Aug 2026); no live voice agent found in release notes. [Release notes](https://support.bolt.new/release-notes) | Normal chat composer. | Confirms dictation is table stakes; live voice agents are newer and differentiated. |
| **Windsurf / Cascade** | Voice input transcribes speech to text only; docs are now under Devin Desktop's Cascade. [Cascade docs](https://docs.windsurf.com/desktop/cascade/cascade) | Normal composer; no live voice agent documented. | Covers the “Windsurf voice?” question: dictation, not a conversation/approval surface. |

### Minimal agent chat composer / approval flow (synthesis — inference for Scarpa)

1. **One thread and one authority.** Phone and desktop show the same conversation and project;
   the desktop/agent host is authoritative. A pending proposal/question never appears “accepted”
   on the phone until the host confirms. The Codex Mobile issue is the cautionary tale.
2. **Composer states, not pages.** Idle (type + mic), listening (live partial or honest “speech
   goes to desktop”), running (Stop replaces Send; typing steers), and pending request (card
   docked above composer). Do not navigate to a separate call screen; keep typing available
   (unlike Lovable's call mode).
3. **Voice turns are ordinary messages.** A voice turn keeps the normal user bubble with a small
   mic/waveform badge; dictation can be edited before send; hands-free “conversation mode” is an
   optional layer with a confirm step, not the only way to talk.
4. **Questions are cards, not modals.** One open question docks; answer chips + “or talk” + typed
   answer; `question_answer` is distinct from a steering message. This is the OpenCode pattern
   and maps directly to Scarpa's scale/material/annotation questions.
5. **Approvals are explicit taps and never spoken.** Lovable says it plainly: nothing said aloud
   approves an action. For Scarpa, Accept/Reject/Edit are card buttons; spoken “accept” may
   surface the card but never commits. Follow-me standing consent, if any, must be a visible,
   scoped mode with Stop — not a hidden “Always allow”.
6. **Spoken output is a summary; the screen holds the evidence.** “Two proposals are ready” beats
   reading IDs, URLs, register counts or coordinates. Cursor's ~30-word spoken summary and
   avoid-paths/hashes rule is the right register; OpenCode's 5 s/20 s progress lines are the right
   cadence for long work, never while the user is talking.
7. **Local host owns files and keys.** Codex Mobile and OpenCode both keep the work on the
   computer and make the phone a thin client. Scarpa should go further: the local loop works
   without an account; cloud providers are optional and disclosed per use.

## 4. AEC / paper-to-plan prior art (brief; depth in `field-workflow.md`)

| Product | Verified capture / calibration / correction flow | Scarpa read |
|---|---|---|
| **Magicplan** | Import a photo of an existing plan, “place the scale on a known measurement” (manual or Bluetooth laser), then draw; **scale cannot be changed after creating the plan**. LiDAR room scan auto-detects walls/doors/windows, but struggles with open-plan, stairs, glass; manual corner mode exists; pricing lists offline fieldwork and unlimited cloud storage; exports are generated in Magicplan Cloud. [Import/scale](https://help.magicplan.app/import-and-digitalize-an-existing-floor-plan) · [Room methods](https://help.magicplan.app/creating-rooms-in-magicplan) · [Pricing](https://www.magicplan.app/pricing) · [Export](https://help.magicplan.app/export-your-projects) | Scale calibration is a first-class step, not a settings toggle. Scarpa can improve on Magicplan by allowing scale revision with recalculation/provenance. |
| **Polycam** | Floorplan Trace: photo/upload → click two points on a known dimension + enter real length → editable walls/rooms/3D; all digitised walls **default to 8 ft** unless changed. LiDAR required for floorplan capture; standard interiors advertised around ±0.5 in, conditions can widen it. [Trace](https://learn.poly.cam/hc/en-us/articles/51663193537812-How-to-Digitize-a-Floorplan-in-Polycam) · [Floor plans](https://poly.cam/floor-plans) · [Accuracy](https://learn.poly.cam/hc/en-us/articles/50434745985556-How-Accurate-are-Polycam-Scans) | Known measurement is the anchor; prefilled defaults (8 ft walls) are exactly what Scarpa's `UNCLAIMED`/question flow must avoid. |
| **Matterport** | Measurement accuracy depends on capture device and coverage; wall-to-wall/floor-to-ceiling most reliable; schematic floor plans approximate; guidance says check with laser/tape and correct scan misalignments **during capture**; active-depth vs 360/smartphone captures have very different errors. [Accuracy](https://support.matterport.com/s/article/How-accurate-are-dimensions-in-Matterport-Spaces?language=en_US) · [Floor plans](https://support.matterport.com/s/article/Best-Practices-for-Schematic-Floor-Plans?language=en_US) | Carry capture method and confidence with every measurement; never present scan-derived geometry as equally trustworthy across devices. |
| **Canvas** | LiDAR iPad/iPhone scanning; case studies put most CAD measurements within 1–2% of manual checks; user-provided manual dimensions override scan “where possible”; docs admit assumptions where the sensor did not observe something (e.g. window behind curtains). [Accuracy](https://support.canvas.io/article/5-what-kind-of-accuracy-can-i-expect-from-canvas) · [Manual dims](https://support.canvas.io/article/198-how-to-submit-manual-dimensions-to-canvas) | Human-measured values should outrank inferred ones and be labelled as such. Good precedent for Facts vs Estimates. |
| **OpenSpace** | 360° walk capture (an image every 0.5 s, i.e. ~2 fps) is timestamped and mapped to floor plans; coverage sheet confirms gaps, shows Field Notes and lets you verify coverage; capture errors occur when the drawing doesn't match the site or wrong sheet/camera blocked. [Capture](https://www.openspace.ai/products/capture) · [Errors](https://support.openspace.ai/hc/en-us/articles/41951439164691-Capture-Errors) | Precedent for a time-indexed visual record linked to plan location and explicit coverage/error states. Scarpa should keep that timeline local and select moments by speech. |
| **Maket** | Upload PDF/JPG/PNG (residential only); AI recognises walls/rooms; if wrong, paid plans include human “recognition assistance” (Pro reviews every upload); terms: AI outputs are conceptual only, do not verify measurements/dimensions/scale, not for construction/permitting. [Upload help](https://help.maket.ai/en/articles/13578358-upload-your-own-floor-plan-pdf-or-image-to-an-editable-plan) · [Terms](https://www.maket.ai/legal/terms-and-conditions) | Even a shipping floor-plan generator disclaims scale/measurement. Scarpa must not let VLM recognition become measured geometry. |
| **Snaptrude** | Import image/PDF, scale by two points/known dimension or graphic scale, then model; agent can recreate CAD/PDF/scanned plans as an editable model; cloud credits/plans. [Import help](https://help.snaptrude.com/en/articles/9459468-import-an-image) · [Site](https://www.snaptrude.com/) | Underlay+trace+scale is the established pattern; Scarpa's increment is live paper capture with deterministic measurement and confirmation. |
| **Bluebeam Revu MCP / Autodesk Build** | Bluebeam's MCP reads text, creates markups, sets page scale, lists metadata; **“Non-textual drawing details, such as linework and shapes, are not transmitted”**, visual symbol search via prompt returns nothing, and no measurement command beyond page scale is listed. Autodesk Build similarly asks users to calibrate a PDF before measuring; issues/photos attach to sheets and markups promote across versions. [Bluebeam MCP](https://support.bluebeam.com/revu/resources/revu-mcp.html) · [Build markups](https://help.autodesk.com/cloudhelp/ENG/Build-Sheets/files/sheets-markups/Feature_Markups.html) | Strongest precedent for keeping geometry out of the LLM. Scarpa can be better: let the agent call kernel commands that compute geometry, returning results with provenance, instead of denying all geometry tools. |
| **Autodesk Forma** | Cloud site design with AI Site Automation, assistant pulling site data/orthophotos, and metrics; not a field paper-capture tool. [Forma](https://www.autodesk.com/products/forma-site-design/product-details) · [AU 2026](https://www.autodesk.com/blogs/design-with-forma/what-autodesk-forma-announced-au-2026) | Confirms AEC AI is moving to agents orchestrating domain tools; the model must remain the domain truth. |

**AEC lessons for UX (inference).** Calibration should be a **question in the flow**, not a hidden
setting: “What is this scale?” / “What is this wall's real length?”. Defaults are dangerous
(Polycam's 8 ft; Magicplan locks scale) — show them, ask, and allow revision. Correction is normal
— budget for edit/undo and human review rather than one-shot magic. Every measured value needs
capture method + calibration state; a photo/VLM reading is never “measured”. Field tools advertise
offline use (Magicplan) while still being cloud-backed for storage/exports — Scarpa's local-first
loop is a genuine differentiator, not just ideology.

## 5. Does anyone actually resolve “this/here” from speech + camera timing?

| Capability / product | Status | What is documented |
|---|---|---|
| Meta “Hey Meta, look and…” | **Shipped** (select English markets) | Sends a **photo** to Meta's cloud; not a rolling video buffer or word-timed anchor. [Help](https://www.meta.com/help/smart-glasses/articles/voice-controls/ask-meta-ai-about-what-you-see-ray-ban-meta-smart-glasses) |
| Meta Live AI | **Shipped, limited rollout** | Camera+mic continuously active for the session; LED stays on; interrupt with “Stop”/new question. No public word-level frame selection contract. [Help](https://www.meta.com/help/smart-glasses/articles/ray-ban-meta/live-ai-ray-ban-meta-glasses) |
| ChatGPT GPT-Live-1.2 video | **Shipped** (paid mobile; API) | Full-duplex, sampled video; up to 8 frames per delegation; warns it may miss brief movement/small text; earlier images remain. No “this frame at this word” guarantee. [Video guide](https://developers.openai.com/api/docs/guides/voice-webrtc.md) · [Delegation](https://developers.openai.com/api/docs/guides/live-delegation.md) |
| Gemini Live + Guided Vision | **Shipped** (Android/iOS; Guided Vision Android) | 1 FPS JPEG API, ordering not guaranteed; Guided Vision gives spoken cues to reframe/pan/centre. That is asking the user to align the view, not resolving a past “here”. [Guided Vision](https://support.google.com/gemini/answer/18365638) · [API ref](https://ai.google.dev/api/live) |
| Alexa+ Visual input | **Shipped** on compatible Echo Show | Continuous visual awareness during conversation plus remembered visual context across recent conversations; no sync/pointing contract published. [Camera settings](https://www.amazon.com/gp/help/customer/display.html?nodeId=TNbkumeinxKMvIRvJ0) |
| Snap Ask SPECS `Share View` | **Shipped** | Explicit camera share + confirmation; LED flashes; “only sees your view when you choose to share it”. Explicit snapshot/stream, not automatic temporal anchoring. [Ask SPECS](https://support.specs.com/hc/en-us/articles/56276959213588-Ask-SPECS-AI-assistant) |
| Apple Camera Siri | **Shipped beta** | Tap to ask about the current frame; follow-up conversation. Not continuous video. [Help](https://support.apple.com/guide/iphone/siri-ai-use-siri-mode-in-camera-iphu1x9m94ybz8j/27/ios/27) |
| Codex “Take a look at this” Appshot | **Shipped** on desktop (voice phrase on macOS with Screen context) | Attaches the frontmost window's screenshot + available text; deliberate, current-context snapshot. [Appshots](https://developers.openai.com/codex/appshots) · [Voice notes](https://developers.openai.com/codex/whats-new) |
| XREAL AURA + Gemini | **Shipped** 28 Oct 2026 | After Share view, Gemini can highlight what to focus on in the room or on a screen; AR hardware, not paper measurement. [Google](https://blog.google/products-and-platforms/platforms/android/xreal-aura) |
| Project Astra glasses | **Research / prototype** | Cross-device memory and prototype glasses; the shipping phone camera experience is Gemini Live, not branded Astra. [DeepMind](https://deepmind.google/models/project-astra) · [Live help](https://support.google.com/gemini/answer/15274899) |
| Word-level “here/this” → exact frame in a local ring buffer, with provenance/ambiguity | **Not documented in any surveyed product** | The open space Scarpa can own; internal vendor implementations may exist but are not public contracts. |

**Inference.** Current products have solved “ask about what is in view now”, rough session-level
context, reframing guidance and barge-in. They have **not** made a public promise that a deictic
word maps to a deterministic, auditable frame with pre/post-roll and a “couldn't get a clear
frame / which one?” state. That is exactly where Scarpa's “camera just talks” can be more trustworthy
than a live-video assistant: keep the clock and frame choice local, show provenance, ask when
ambiguous, and send the provider a small evidence packet rather than a continuous feed.

## 6. Ranked ideas worth borrowing (15)

Confidence is my assessment of fit with Scarpa's constraints, not a vendor claim.

1. **Event-clocked local frame pins; never send a continuous stream to the cloud as the sensor.**
   OpenAI samples/resizes and sends ≤8 frames per delegation; Gemini caps at 1 FPS and does not
   guarantee cross-modal ordering; Copilot warns about wrong-window answers; video costs
   $4.20/hour active. Scarpa: local session clock, word/phrase timestamps, candidate frames ±
   pre/post-roll, provenance chip. **High.**
2. **Voice is an input mode, not a separate bot or call screen.** OpenCode/Claude/Devin keep one
   thread; Lovable's call mode blocks typing. Scarpa: persistent composer; voice turns are normal
   bubbles; a live call overlay, if any, never hides the chat. **High.**
3. **Dictation is a draft; plan changes are explicit taps; spoken “yes” never commits.** OpenCode
   and Replit never auto-send dictation; Lovable says nothing said aloud approves an action;
   OpenAI's agentic-tools help says spoken approval is not supported; Codex/OpenCode use pending
   cards. Scarpa: voice may start/stop follow-me but each commit is Accept on a card; voice
   “accept” only surfaces the proposal. **High.**
4. **Docked, non-modal question cards with voice + chips + typed answer.** OpenCode docks a
   pending request above the composer and answers via `question_answer`/`reply_permission`, not a
   steered message. Scarpa: scale/material/annotation cards stay above the Talk button; at most
   one docked; no modal, no invented answer. **High.**
5. **One host authority; no optimistic state on the phone.** Codex Mobile's reported “Thinking”
   vs desktop waiting-for-approval mismatch shows what breaks when state forks. Scarpa: mobile
   shows Pending until desktop publishes accepted/rejected; reconnect marks “last known”. **High.**
6. **Short spoken summaries, full evidence on screen.** Cursor Mobile's voice answers start with a
   ~30-word summary and avoid URLs, long paths, commit hashes and tool names; OpenCode emits
   progress only after quiet gaps. Scarpa: say “Two proposals are ready; one needs a scale”,
   never read IDs/coordinates/register counts. **High.**
7. **Desktop host owns files, credentials and the loop; phone is a thin remote.** OpenCode keeps
   files on the computer; Codex Mobile says files/credentials/permissions stay on the host.
   Scarpa: no account needed for local use; phone never holds provider keys; core sensing works
   offline from cloud. **High.**
8. **Explicit “look/Share view” snapshot as fallback + manual Mark frame.** Snap asks to Share
   View and shows an LED; Codex Appshot attaches the current window on purpose; Apple asks about a
   frame. Scarpa: automatic “look at this here” first, manual Mark frame and explicit “look now”
   when speech is ambiguous or the buffer lost the moment. **High.**
9. **Ask for a better view, and ask “which one?” instead of guessing.** Guided Vision gives spoken
   pan/tilt/step-back cues; Snap requires confirmation before camera access. Scarpa: deterministic
   blur/quad/motion checks plus a question card; never silently substitute a later frame. **High.**
10. **Camera/mic truth and stop semantics are local, visible and not auto-resumed.** ChatGPT's
    camera is active only when live video is on; Gemini turns off on leave/lock and does not
    auto-resume then (but does after Hold); Meta's LED stays on for Live AI. Scarpa: stop on
    background/lock; require explicit Resume; no auto-on after Hold; chips reflect local tracks
    and desktop sensing separately. **High.**
11. **Scale calibration as a first-class question with a known dimension and provenance.**
    Magicplan requires placing scale on a known measurement before tracing; Polycam asks for two
    points + real length; Maket disclaims measurement/scale. Scarpa: ask scale/known length, keep
    `calibration: unclaimed` until answered, allow revision; never guess. **High.**
12. **Agent calls kernel commands; the LLM never supplies geometry.** Bluebeam MCP transmits text
    and markups but not linework/shapes, and leaves measurement in Revu tools. Scarpa can do
    better: agent proposes operations and calls Blood/Rust commands that return computed results
    with Derivations/residuals; LLM reads results, never invents numbers. **High.**
13. **Provider choice with visible capability and cloud disclosure.** Rabbit OS3 supports BYOK
    across 12 providers; OpenCode can switch voice engines; Cursor separates voice and coding
    models. Scarpa: provider/model profiles (vision, tools, streaming, context), per-use cloud
    disclosure, typed errors, offline/mock default; keys on host. **High** (relevant to the
    provider addendum).
14. **Phone + desktop, not a new AI gadget.** Humane bricked, the current Rabbit r1 is sold with
    an OS3 subscription ($199 first year, then $240/year), Rokid drains the phone, SPECS costs
    $2,195, Meta Display $799. Scarpa: use the architect's existing phone camera and desktop
    compute; revisit glasses only if a measured field trial demands it. **High.**
15. **One continuous project conversation/memory across surfaces, kept local.** OpenCode/Claude
    keep voice and text in one history; Rabbit markets one memory across surfaces; Codex Mobile
    resumes host threads. Scarpa: one local project/session store; phone and desktop relay window
    show the same turns; memory is scoped to the project and user-controlled. **Medium-high.**

## 7. Impressive but wrong for Scarpa

- **Continuous full-duplex cloud video as the sensing layer.** It is the hot demo (GPT-Live-1.2,
  Gemini Live, Meta Live AI), but it samples, is order-unreliable, uploads bystanders, costs
  per minute and hides which frame mattered. Wrong for measurement and for local-first.
- **Always-listening / wake-word-free ambient capture with visual memory.** Alexa's visual input
  and Meta Live AI are convenient, but Meta acknowledged an audio-capture bug and Alexa+ shares
  chat history across household profiles by default. Scarpa should be push/tap-to-talk with a hard
  local stop; no ambient retention.
- **A dedicated Scarpa gadget (pin/glasses/puck).** Humane bricked, Rabbit bundled a subscription,
  Rokid drained the phone, and SPECS costs $2,195. The phone is already the camera and touch
  surface; the desktop is already the compute.
- **Voice-only approval, “Always allow”, or auto-approve for plan edits.** Cursor's
  [Auto-review](https://cursor.com/blog/agent-autonomy-auto-review) and Lovable/Codex's “Always
  approve” are reasonable for coding/connectors; for geometry edits they are the wrong risk
  profile. Follow-me standing consent must be explicit, scoped, visible and stoppable — never a
  blanket permission.
- **Generative floor-plan AI as the authority.** Maket itself calls AI output conceptual and
  unverified for measurements/scale; Polycam defaults wall height to 8 ft; Magicplan locks scale.
  Use recognition only as a proposal/underlay; kernel measurements and user answers supply facts.
- **Replacing chat with a call screen.** Lovable's voice call hides the composer; Scarpa's field
  user needs to type, tap a chip, or read provenance while the mic is open. Overlay voice on the
  thread, never replace it.
- **AR overlays, palm projection and gesture-first input as the primary UI.** XREAL/SPECS/Humane
  are technically impressive but add hardware and interaction risk before the core paper loop
  works. A future relay-window highlight is optional; the phone's Talk button is the primary input.
- **“Cloud orchestrator + BYOK” presented as local-first.** Rabbit OS3 runs in the cloud and reads
  connected-computer files through Rabbit's servers even with your own model key. Provider choice
  is not data locality; Scarpa's agent host must be the local desktop.
- **VLM visual search/counting as takeoff.** Bluebeam deliberately does not send linework/shapes
  to the model and has no prompt-driven visual search. Scarpa must not let a VLM count walls,
  doors or areas; those are kernel queries.

## 8. White space, failure modes, open questions, what to measure

**White space (inference).** No surveyed product combines: (a) local desktop agent host with
project/plan authority, (b) phone camera as a local sensor with event-selected evidence, (c) a
general provider-agnostic intern that can ask questions and call plan tools, and (d) an honesty
register with `PROPOSED`/unclaimed/typed refusal. OpenCode/Codex Mobile are closest on (a)/(c) and
phone approvals; ChatGPT/Gemini/Meta are closest on voice-vision; Bluebeam/Magicplan/Polycam are
closest on domain boundaries/calibration. Scarpa's edge is the **combination**, not any single
feature.

**Failure modes the prior art demonstrates (design them out, not just handle):**

- stale or wrong frame: model references an earlier image after sharing stops (OpenAI docs), or
  answers from the wrong window after fast switching (Microsoft docs);
- missed gesture/fast pencil stroke or misread small text because of sampling/resizing (OpenAI
  docs) or 1 FPS (Gemini API);
- ambient capture without a wake word (Meta acknowledged such a bug in Oct 2026) and
  camera/screenshare still on when only mic is muted (Gemini privacy guides);
- approval/question state mismatch between phone and host (Codex issue #27006), or optimistic UI
  claiming a commit before the host applies it;
- camera auto-resuming after Hold (Gemini) or capture continuing across tab switch/background;
- thermal/battery collapse on the phone when it is both camera, browser, ASR and AI client
  (Rokid's companion-app drain; Humane's thermals);
- cloud dependency/cost shock: $0.07/min video, subscriptions, bricked devices when servers end;
- over-chatty clarification or interruption during pauses (Gemini reviews; OpenAI community
  interruption report);
- bystander privacy and document confidentiality: paper may contain client names, sites, notes;
  blurring faces in one product (Meta) is not a general solution for drawings/photos.

**Suggested phasing (opinion; aligns with other memos).**

- **P0 — interaction truth:** two-tab phone UX, tap/hold-to-talk, explicit Mark frame/look,
  state-synced question/proposal cards, no cloud video; fake-host tests for pending/decided states.
- **P1 — local evidence:** session clock + rolling buffer + ASR word timestamps + frame resolver
  with provenance/ambiguity/unclear states; deterministic fake-clock and synthetic-pointing tests.
- **P2 — provider-agnostic intern:** selected-frame evidence packets, tools/ask_user/kernel
  commands, capability checks, cloud-disclosure UI, per-provider typed errors; mock providers by
  default. Follow-me is one stress case on this loop.
- **P3 — optional accelerants:** realtime voice front-end or glasses/AR overlay only after P0–P2
  are measured; keep them removable and off by default.

**Open questions for the principal.**

- Is camera-on the default after pair, or per-session confirmation with Camera tab ready? (Snap
  confirms per Share View; ChatGPT/Gemini require a camera tap; brief wants camera default.)
- What exactly may a follow-me standing consent cover, for how long, and how is it displayed and
  revoked? (Lovable's broad “Always allow” is the kind of standing permission to avoid.)
- How much visual evidence may a cloud provider receive by default: one frame, a contact sheet,
  or only after an explicit “send to provider” confirmation? What is the default provider when
  none is configured?
- What buffer duration is worth the phone's storage/battery (20 vs 30 min)? Media memo owns the
  number; UX only promises “the moment you just spoke about” within the advertised window.
- Do we allow an optional realtime voice model at all, or keep ASR→text→agent→TTS as the only
  auditable loop? Prior art shows realtime models are good conversation partners but poor
  evidence clocks.

**What must be measured before claiming (must be lab/field evidence, not demo):**

- speech-anchor to frame alignment error (ms) across devices, and drift over 20–30 min;
- frame-selection success for “this/here/that corner” with pointing/pencil, and ambiguity/unclear
  rate; never silently substitute a later frame;
- false-accept rate for voice-triggered commits (target: **0** for plan edits; only taps count);
- end-to-end latency: speech end → transcript → question/card/proposal; first spoken word vs tool
  result; cancel/barge-in stop time; reconnection/state convergence;
- phone battery/thermal and storage of camera + ring buffer + browser page on low/mid-range
  Android and iOS; network load on local Wi-Fi;
- provider cost/latency/failure matrix for real cloud providers, plus proof that mock/offline mode
  works with zero network; no pixel leaves the machine until disclosure/consent;
- user comprehension of “PROPOSED”, calibration unclaimed, provenance chip, and Follow me stop;
  question cadence/annoyance in a real paper-drafting session.

**Survey limits.** Desk research only; no hands-on trials, no vendor briefings, no code inspection
of closed products. Independent reviews and third-party reports cited above are observations, not
Scarpa measurements. Product availability, pricing and privacy terms change;
re-check before publication or procurement. The "no product does X" statements are limited to
the pages surveyed and should be treated as a design hypothesis to test, not a market guarantee.
