package p;

class Rule {
    static class Handler {
        final String tag;

        Handler(Handler input) {
            tag = input == null ? "rule" : input.tag + "+";
        }
    }

    Handler matchAndApply(Handler input) {
        return input;
    }
}
