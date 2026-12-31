# Language tests

Measured on 31 December 2026 in a Linux VM (4 vCPU, TinyASR code revision
`c2e03f26442ab2e4b9e14c3919a85eede2f86d84`). The VM has no physical
microphone. Accuracy clips were decoded from WAV files. The end-to-end
hotkey loop used a PulseAudio virtual microphone (`openflow_mic`) fed with
the same samples.

Release-to-insert latency is the time from hotkey release until cleaned text
has been pasted and the previous clipboard restored. It includes TinyASR's
full-context second pass (`Transcription`, beam 4), cleanup, and insertion.

## English

Clip: public-domain JFK sample, 11.0 s, 16 kHz.

Reference opening: “And so, my fellow Americans, ask not what your country can do for you…”

TinyASR (`en-es-it-pt`):

> And so my fellow Americans. Ask not what your country can do for you. Ask what you can do for your country.

Language ID: English, p ≈ 0.88.  
Load ≈ 185 ms. First streaming partial ≈ 75–120 ms after audio starts.
Second pass on the in-memory clip: **179 ms**.

Hotkey loop on the virtual microphone: hold `Ctrl+Space`, play the clip,
release. After release, cleaned text landed in Mousepad in **729 ms**.
The inserted text matched the transcript above. History stored the same
sentence.

## Hindi

FLEURS Hindi test clips, Hindi pack `hi-mr-ur`, language `hi`.

| Reference | TinyASR |
| --- | --- |
| यह कहते हुए कि वे चीन के आर्थिक उत्पादन के आधार पर बनाए जाएँगे, उन्होंने कटौती के लिए कोई आँकड़ा निर्धारित नहीं किया. | यह कहते हुए कि वे चीन के आर्थिक उत्पादन के आधार पर बनाए जाएंगे, उन्होंने कटौती के लिए कोई आंकड़ा निर्धारित नहीं किया. |
| मनोविज्ञान सहित विज्ञान के सभी मामलों पर अरस्तू के विचारों को स्वीकार किया जाता है। | मनोविज्ञान सहित विज्ञान के सभी मामलों पर अरस्तु के विचारों को स्वीकार किया जाता है. |
| स्कीइंग मार्ग को एक हाईकिंग (लंबी पैदल यात्रा) मार्ग जैसा ही सोचें। | Skiing mark को एक hiking मतलब लंबी पैदल यात्रा मार्ग जैसा ही सोचें. |

Hindi is usable for ordinary sentences. Proper names and English loanwords
are the weak spots: अरस्तू became अरस्तु, and “skiing / hiking” stayed in
Latin script. Language ID correctly chose Hindi.

Hotkey loop with the first FLEURS clip: second pass **174 ms**,
release-to-insert **918 ms**. The inserted sentence matched the table.

A second pass on an 8 s clip took about 140–180 ms after the audio was
already in memory. Streaming a whole clip as fast as the CPU allows took
about 1.4–1.9 s, which is faster than real time.

## Hinglish

MUCS 2021 Hindi-English tutorial clips. Language ID called these Hindi
(p ≈ 0.97–0.99).

Hindi pack, one clip:

Reference: यहाँ हम अपने ऑपरेटिंग सिस्टम के रूप में gnu/linux और लिबरऑफिस वर्जन 334 का उपयोग कर रहे हैं

TinyASR:

> यहाँ हम अपने operating system के रूप में GNU Linux और LibreOffice version 3.3.4 का उपयोग कर रहे हैं.

English words stayed in Latin script and the Hindi frame stayed in
Devanagari. That is the right behaviour for mixed speech.

Hotkey loop with this clip: second pass **192 ms**, release-to-insert
**936 ms**. History stored the mixed-script sentence.

The English pack on the same clip produced phonetic nonsense
(“Yaha Madne operating system Kiru may Genu Linux…”). Use the Hindi pack
for Hinglish, not the English pack.

## What this does not prove

- No live laptop microphone was available. The hotkey path was exercised
  with a virtual microphone, not a person speaking into a headset.
- Synthetic espeak audio was a poor match for TinyASR and is not used as
  an accuracy claim.
- TinyASR recognizes one language per utterance. Auto-detect picks that
  language with tinylid before the final pass.
