/// The node mascot. With an argument, it says it — which is the entire point of
/// the command, and which `help` claims it does.
const COW: [&str; 5] = [
    "  ^__^",
    "  (oo)\\_______",
    "  (__)\\       )\\/\\",
    "      ||----w |",
    "      ||     ||",
];

pub fn handle(args: Vec<&str>) -> String {
    if args.is_empty() {
        return COW.join("\n");
    }

    // One word per line inside the bubble, as cowsay does, with the bubble
    // drawn around the widest line so the edges line up.
    let speech: Vec<String> = args.iter().map(|word| format!("< {} >", word)).collect();
    let width = speech
        .iter()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(0);

    let mut out = vec![format!(" {}", "_".repeat(width + 2))];
    out.extend(speech);
    out.push(format!(" {}", "-".repeat(width + 2)));
    out.extend(COW.iter().map(|line| line.to_string()));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_argument_there_is_only_the_cow() {
        let out = handle(vec![]);
        assert!(out.contains("(oo)"), "{}", out);
        assert!(
            !out.contains('<'),
            "an empty speech bubble was drawn: {}",
            out
        );
    }

    #[test]
    fn a_message_is_shown_above_the_cow() {
        let out = handle(vec!["moo"]);
        assert!(out.contains("< moo >"), "{}", out);
        assert!(out.contains("(oo)"), "the cow disappeared: {}", out);
        assert!(
            out.find("< moo >").unwrap() < out.find("(oo)").unwrap(),
            "the speech should come before the cow"
        );
    }

    #[test]
    fn the_bubble_is_the_same_width_at_both_ends_and_wider_than_the_speech() {
        let out = handle(vec!["a", "longer"]);
        let lines: Vec<&str> = out.lines().collect();
        let top = lines[0];
        let bottom = lines
            .iter()
            .find(|l| l.starts_with(' ') && l.contains('-'))
            .unwrap();

        assert_eq!(
            top.chars().count(),
            bottom.chars().count(),
            "the bubble is ragged: {:?}",
            lines
        );

        // Only the speech lines, not the borders or the cow.
        let widest = lines
            .iter()
            .filter(|l| l.starts_with('<'))
            .map(|l| l.chars().count())
            .max()
            .unwrap_or(0);
        assert!(
            top.chars().count() > widest,
            "the bubble should overhang the speech: {:?}",
            lines
        );
    }

    #[test]
    fn several_words_become_several_lines() {
        let out = handle(vec!["two", "words"]);
        assert!(out.contains("< two >"));
        assert!(out.contains("< words >"));
    }
}
