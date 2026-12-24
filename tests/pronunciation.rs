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
    let mut said: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    let mut wrong = Vec::new();
    let mut rows = 0;
    for line in LIST.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let field: Vec<&str> = line.split('\t').collect();
        assert!(field.len() == 3, "not three fields: {line}");
        let (word, sound, sentence) = (field[0], field[1], field[2]);
        let heard = said.entry(sentence).or_insert_with(|| {
            let sounds: Vec<String> = engine.plan_text(&khana::tts::speech_clean(sentence)).into_iter().flat_map(|(_, p)| p.into_iter().map(|x| x.0)).collect();
            format!(" {} ", sounds.join(" ").split_whitespace().filter(|s| *s != "|").collect::<Vec<_>>().join(" "))
        });
        rows += 1;
        if !heard.contains(&format!(" {sound} ")) {
            wrong.push(format!("{word}: should say {sound}\n     {sentence}\n    {heard}"));
        }
    }
    assert!(rows > 500, "only {rows} words in the list");
    assert!(wrong.is_empty(), "\n{} of {rows} words are not said as listed:\n{}\n", wrong.len(), wrong.join("\n"));
}
