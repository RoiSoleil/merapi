class Pedantic {
    enum Color { RED, BLUE }
    void together(Color c) { switch (c) { case RED -> { } case null, default -> { } } }
    void apart(Color c) { switch (c) { case RED -> { } case null -> { } default -> { } } }
    void guarded(Color c, int n) { switch (c) { case RED -> { } case Color x when n > 1 -> { } default -> { } } }
    void all(Color c) { switch (c) { case RED -> { } case BLUE -> { } case null, default -> { } } }
    void omitted(Color c) {
        switch (c) {
            case RED -> { }
            //$CASES-OMITTED$
            case null, default -> { }
        }
    }
    void old(Color c) { switch (c) { case RED: break; case null: default: break; } }
    void plain(Color c) { switch (c) { case RED -> { } default -> { } } }
    void object(Object o) { switch (o) { case Color.RED -> { } case null, default -> { } } }
}
