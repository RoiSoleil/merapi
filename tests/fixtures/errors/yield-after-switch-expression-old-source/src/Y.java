class Y {
    String before(int i) {
        switch (i) {
            case 1: { yield "a"; }
        }
        return "";
    }

    String expression(int i) {
        return switch (i) {
            case 1 -> { yield "one"; }
            default -> "other";
        };
    }

    void after(int i) {
        switch (i) {
            case 1: { yield 2; }
        }
    }
}
