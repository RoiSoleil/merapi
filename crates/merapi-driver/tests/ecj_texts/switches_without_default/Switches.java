class Switches {
    enum Color { RED, GREEN }

    int all(int i, String s, Color c, Object o) {
        switch (i) {
            case 1:
        }
        switch (s) {
            case "a" -> { }
        }
        switch (c) {
            case RED:
            case GREEN:
        }
        switch (c) {
            case RED:
            default:
        }
        switch (c) {
            case RED:
            //$CASES-OMITTED$
            default:
        }
        switch (o) {
            case String t -> { }
            default -> { }
        }
        return switch (c) {
            case RED -> 1;
            default -> 2;
        };
    }
}
