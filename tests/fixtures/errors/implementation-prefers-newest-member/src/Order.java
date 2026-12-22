class Bound {
}

interface Defaults {
    Object v(Bound a);

    default <S extends Bound> Number v(S a) {
        return null;
    }
}

interface Action {
    Object a(String x);
}

abstract class Twice<T> {
    protected static String a(String x) {
        return null;
    }

    String a(T x) {
        return null;
    }
}

abstract class Both extends Twice<String> implements Action {
}
