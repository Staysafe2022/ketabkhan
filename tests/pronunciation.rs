//! Words and their sounds (tests/pronunciation.tsv), read by the whole way the app reads: the cleaning of the text, the word
//! lists, the speech model and the rules after it. A fix that a later rule breaks is named here. Without the speech model
//! (models/parsigo, or KHANA_MODELS) there is nothing to check, and the test says so and passes.

const LIST: &str = include_str!("pronunciation.tsv");

#[test]
fn every_word_is_said_as_listed() {
    let model = khana::vocab::models_dir().join("parsigo/model");
    if !model.join("onnx").exists() {
        eprintln!("no speech model in {}: pronunciation not checked", model.display());
        return;
    }
    let engine = khana::tts::Engine::new(&model).expect("the speech model");
    engine.g2p.set_lexicon(&[]);
    // the sentences are shared out among four threads; the rows of one sentence stay together
    const THREADS: usize = 4;
    let mut sentences: Vec<(&str, Vec<(&str, &str)>)> = Vec::new();
    let mut place: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for line in LIST.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let field: Vec<&str> = line.split('\t').collect();
        assert!(field.len() == 3, "not three fields: {line}");
        let at = *place.entry(field[2]).or_insert_with(|| {
            sentences.push((field[2], Vec::new()));
            sentences.len() - 1
        });
        sentences[at].1.push((field[0], field[1]));
    }
    let rows: usize = sentences.iter().map(|x| x.1.len()).sum();
    let check = |first: usize| {
        let mut wrong = Vec::new();
        for (sentence, words) in sentences.iter().skip(first).step_by(THREADS) {
            let sounds: Vec<String> = engine.plan_text(&khana::tts::speech_clean(sentence)).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect();
            let heard = format!(" {} ", sounds.join(" ").split_whitespace().filter(|s| *s != "|").collect::<Vec<_>>().join(" "));
            for (word, sound) in words.iter().filter(|x| !heard.contains(&format!(" {} ", x.1))) {
                wrong.push(format!("{word}: should say {sound}\n     {sentence}\n    {heard}"));
            }
        }
        wrong
    };
    let wrong: Vec<String> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..THREADS).map(|n| { let check = &check; s.spawn(move || check(n)) }).collect();
        threads.into_iter().flat_map(|t| t.join().expect("a thread of the check")).collect()
    });
    assert!(rows > 500, "only {rows} words in the list");
    assert!(wrong.is_empty(), "\n{} of {rows} words are not said as listed:\n{}\n", wrong.len(), wrong.join("\n"));
}
