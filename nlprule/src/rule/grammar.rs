use super::engine::composition::{GraphId, MatchGraph, MatchSentence, PosMatcher};
use crate::tokenizer::tag::PosIdInt;
use crate::types::*;
use crate::utils::{self, regex::Regex};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum Conversion {
    Nop,
    AllLower,
    StartLower,
    AllUpper,
    StartUpper,
}

impl Conversion {
    fn convert(&self, input: &str) -> String {
        match &self {
            Conversion::Nop => input.to_string(),
            Conversion::AllLower => input.to_lowercase(),
            Conversion::StartLower => utils::apply_to_first(input, |c| c.to_lowercase().collect()),
            Conversion::AllUpper => input.to_uppercase(),
            Conversion::StartUpper => utils::apply_to_first(input, |c| c.to_uppercase().collect()),
        }
    }
}

/// An example associated with a [Rule][crate::rule::Rule].
#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Example {
    pub(crate) text: String,
    pub(crate) suggestion: Option<Suggestion>,
}

impl Example {
    /// Gets the text of this example.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Gets the suggestion for this example.
    /// * If this is `None`, the associated rule should not trigger for this example.
    /// * If it is `Some`, the associated rule should return a suggestion with equivalent range and suggestions.
    pub fn suggestion(&self) -> Option<&Suggestion> {
        self.suggestion.as_ref()
    }
}

/// Re-inflects a matched word: every reading of the token whose tag is accepted by `matcher`
/// is synthesized again from its lemma with the target tags precomputed for that source tag.
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PosReplacer {
    pub(crate) matcher: PosMatcher,
    /// Target tags for each source tag, indexed by the source tag id.
    pub(crate) targets: Vec<Vec<PosIdInt>>,
}

impl PosReplacer {
    fn apply(&self, text: &str, tokens: &[&Token], sentence: &MatchSentence) -> Option<String> {
        let tagger = sentence.tagger();
        let mut fallback: Option<String> = None;

        for token in tokens {
            for data in token.word().tags() {
                let source = data.pos();
                if !self.matcher.is_match(source) {
                    continue;
                }
                let lemma = match data.lemma().id() {
                    Some(lemma) => *lemma,
                    None => continue,
                };
                let targets = match self.targets.get(source.id().value() as usize) {
                    Some(targets) => targets,
                    None => continue,
                };

                for target in targets {
                    for form in tagger.inflect(lemma, *target) {
                        if form != text {
                            return Some(match_case(form, text));
                        }
                        fallback.get_or_insert_with(|| form.to_string());
                    }
                }
            }
        }

        fallback.map(|form| match_case(&form, text))
    }
}

/// Gives `form` the initial capital of `original`, as dictionary forms are lower case.
fn match_case(form: &str, original: &str) -> String {
    if original.chars().next().is_some_and(char::is_uppercase) {
        utils::apply_to_first(form, |c| c.to_uppercase().collect())
    } else {
        form.to_string()
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Match {
    pub(crate) id: GraphId,
    pub(crate) conversion: Conversion,
    pub(crate) pos_replacer: Option<PosReplacer>,
    pub(crate) regex_replacer: Option<(Regex, String)>,
}

impl Match {
    fn apply(&self, sentence: &MatchSentence, graph: &MatchGraph) -> Option<String> {
        let group = graph.by_id(self.id);
        let text = group.text(sentence);

        let mut text = if let Some(replacer) = &self.pos_replacer {
            let tokens: Vec<&Token> = group.tokens(sentence).collect();
            replacer.apply(text, &tokens, sentence)?
        } else {
            text.to_string()
        };

        text = if let Some((regex, replacement)) = &self.regex_replacer {
            regex.replace_all(&text, replacement)
        } else {
            text
        };

        // TODO: maybe return a vector here and propagate accordingly
        Some(self.conversion.convert(&text))
    }

    fn has_conversion(&self) -> bool {
        !matches!(self.conversion, Conversion::Nop)
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub enum SynthesizerPart {
    Text(String),
    // Regex with the `fancy_regex` backend is large on the stack
    Match(Box<Match>),
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Synthesizer {
    pub(crate) use_titlecase_adjust: bool,
    pub(crate) parts: Vec<SynthesizerPart>,
}

impl Synthesizer {
    pub fn apply(
        &self,
        sentence: &MatchSentence,
        graph: &MatchGraph,
        start: GraphId,
        _end: GraphId,
    ) -> Option<String> {
        let mut output = Vec::new();

        let starts_with_conversion = match &self.parts[..] {
            [SynthesizerPart::Match(m), ..] => m.has_conversion(),
            _ => false,
        };

        for part in &self.parts {
            match part {
                SynthesizerPart::Text(t) => output.push(t.clone()),
                SynthesizerPart::Match(m) => {
                    output.push(m.apply(sentence, graph)?);
                }
            }
        }

        let suggestion = utils::normalize_whitespace(&output.join(""));

        // if the suggestion does not start with a case conversion match, make it title case if:
        // * at sentence start
        // * the replaced text is title case
        let make_uppercase = !starts_with_conversion
            && graph.groups()[graph.get_index(start)..]
                .iter()
                .find_map(|x| x.tokens(sentence).next())
                .map(|first_token| {
                    (self.use_titlecase_adjust
                        && first_token
                            .word()
                            .as_str()
                            .chars()
                            .next() // a word is expected to always have at least one char, but be defensive here
                            .map_or(false, char::is_uppercase))
                        || first_token.span().start() == sentence.span().start()
                })
                .unwrap_or(false);

        if make_uppercase {
            Some(utils::apply_to_first(&suggestion, |x| {
                x.to_uppercase().collect()
            }))
        } else {
            Some(suggestion)
        }
    }
}
