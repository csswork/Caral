//! 规则字符串的最小解析：只取出"规则类型"和"目标策略"，用于引用校验。

/// 规则末尾可能跟的修饰参数，不是策略名。
const MODIFIERS: &[&str] = &["no-resolve", "src"];

pub struct RuleRef<'a> {
    pub kind: &'a str,
    pub target: &'a str,
}

/// 解析 `TYPE,payload,TARGET[,no-resolve]`、`MATCH,TARGET`、`AND,((…),(…)),TARGET`。
pub fn parse(rule: &str) -> Option<RuleRef<'_>> {
    let rule = rule.trim();
    let kind = rule.split(',').next()?.trim();
    // 只在括号外切分，逻辑规则 AND/OR/NOT 的 payload 里有逗号
    let mut fields = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    for (i, c) in rule.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                fields.push(rule[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    fields.push(rule[start..].trim());
    while fields.len() > 2 && fields.last().is_some_and(|f| MODIFIERS.contains(f)) {
        fields.pop();
    }
    if fields.len() < 2 {
        return None;
    }
    Some(RuleRef {
        kind,
        target: fields[fields.len() - 1],
    })
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn extracts_targets() {
        assert_eq!(
            parse("DOMAIN-SUFFIX,google.com,代理").unwrap().target,
            "代理"
        );
        assert_eq!(
            parse("IP-CIDR,10.0.0.0/8,DIRECT,no-resolve")
                .unwrap()
                .target,
            "DIRECT"
        );
        assert_eq!(parse("MATCH,Final").unwrap().target, "Final");
        let r = parse("AND,((DOMAIN,a.com),(NETWORK,UDP)),REJECT").unwrap();
        assert_eq!((r.kind, r.target), ("AND", "REJECT"));
        assert!(parse("MATCH").is_none());
    }
}
