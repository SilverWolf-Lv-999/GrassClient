use super::*;

#[test]
fn settings_and_defaults_cover_comments_and_private_messages() {
    let auto = AutoReply::new();
    assert_eq!(
        auto.base
            .settings
            .iter()
            .map(|setting| setting.name)
            .collect::<Vec<_>>(),
        [
            "Bind",
            "Fallback reply",
            "Reply prefix",
            "Reply to comments",
            "Reply to private messages",
            "Use AI",
            "Poll interval"
        ]
    );
    assert_eq!(auto.replyMessage.get(), "收到，感谢你的留言。");
    assert_eq!(auto.replyPrefix.get(), "【Grass AI】");
    assert!(auto.comments.get());
    assert!(auto.messages.get());
    assert!(auto.useAI.get());
    assert_eq!(auto.interval.get(), 30.);
    assert!(!auto.logged_in());
    assert_eq!(auto.status(), "Sign in with Bilibili");
}

#[test]
fn prefix_changes_are_forwarded_to_worker_config() {
    let mut auto = AutoReply::new();
    auto.replyPrefix.set("【Grass AI】");
    auto.sync_config(AiConfig::default());
    assert_eq!(auto.worker_config().replyPrefix, "【Grass AI】");
    auto.replyPrefix.set("【测试】");
    auto.sync_config(AiConfig::default());
    assert_eq!(auto.worker_config().replyPrefix, "【测试】");
}
