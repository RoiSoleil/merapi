class Base {
    String c() {
        return null;
    }

    int d() {
        return 0;
    }

    int e(int[] a) {
        return 0;
    }
}

class Generic<T> extends Base {
    Integer c() {
        return null;
    }

    long d() {
        return 0;
    }

    long e(int[] a) {
        return 0;
    }
}

class Derived extends Generic {
}
