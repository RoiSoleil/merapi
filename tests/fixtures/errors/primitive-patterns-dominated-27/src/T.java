class T {
    static int constants(int v, long w, float f, Character c) {
        return switch (v) {
            case byte b -> 1;
            case 5 -> 2;
            case 300 -> 3;
            case int i -> 4;
        } + switch (w) {
            case int i -> 1;
            case 1L -> 2;
            case Long l -> 3;
        } + switch (f) {
            case int i -> 1;
            case 1f -> 2;
            case 1.5f -> 3;
            case -0f -> 4;
            default -> 5;
        } + switch (c) {
            case int i -> 1;
        };
    }

    static int unconditional(Integer v, long w) {
        return switch (v) {
            case long l -> 1;
        } + switch (w) {
            case long l -> 1;
            case float f -> 2;
        } + switch (v) {
            case Integer i -> 1;
            case int i -> 2;
        };
    }

    static int booleans(boolean v, Boolean w, Comparable<?> c) {
        return switch (v) {
            case true -> 1;
            case false -> 2;
            default -> 3;
        } + switch (w) {
            case true -> 1;
            case false -> 2;
            case null, default -> 3;
        } + switch (v) {
            case true -> 1;
            case false -> 2;
            case Boolean b -> 3;
        } + switch (c) {
            case boolean b -> 1;
            default -> 2;
        };
    }
}
