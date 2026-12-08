class G {
    int f;
    void m(Object o, int i1, int i2) {
        String check = "";
        check = "x";
        switch (o) {
            case String s when s.equals(check) -> {}
            case Integer i when (i1 = 0) == 0 -> {}
            case Long l when i2++ == 0 -> {}
            case Double d when (f = 1) == 1 -> {}
            case Float fl when switch (fl.intValue()) { default -> { int k = 0; k++; yield k == 1; } } -> {}
            default -> {}
        }
    }
}
