class Prim {
    boolean isLong(Object o) {
        return o instanceof long l;
    }
    String describe(Object o) {
        return switch (o) {
            case int i -> "int:" + i;
            case String s -> "str:" + s;
            default -> "other";
        };
    }
    boolean isByte(short s) {
        return s instanceof byte b && b > 0;
    }
}
