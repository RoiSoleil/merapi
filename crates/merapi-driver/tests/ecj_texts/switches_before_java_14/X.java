class X {
    int f(int i) {
        switch (i) {
        case 0, 1: break;
        case 2 + 1, 4 -> { }
        default -> { }
        }
        return switch (i) {
        case 1 -> 2;
        default -> 3;
        };
    }
}
