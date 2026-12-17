package p;

import q.Handler;

class JettyCase {
    static String name() {
        Rule rule = new Rule() {
            @Override
            Handler matchAndApply(Handler input) {
                return new Handler(input) {
                };
            }
        };
        return rule.matchAndApply(new Rule.Handler(null)).tag;
    }
}
