use whyed_code::models::small::context::{
    estimate_tokens, ConversationContext, MAX_CONTEXT_TOKENS,
};

#[test]
fn estimates_tokens_by_characters() {
    assert_eq!(estimate_tokens(""), 0);
    assert_eq!(estimate_tokens("abcd"), 1);
    assert_eq!(estimate_tokens("abcde"), 2);
}

#[test]
fn evicts_old_turns_over_limit() {
    let mut context = ConversationContext::new();
    context.push("user", "кошки");
    context.push("assistant", "рассказ про кошек");
    assert_eq!(context.turn_count(), 2);

    context.push("user", &"а".repeat(1_100_000));

    assert!(context.token_count() <= MAX_CONTEXT_TOKENS);
    assert!(context.compacted_count() >= 1);
    assert!(context.report().contains("256000"));
}
