import java.util.List;

record A<T>(int a, T[] t) {
    public boolean equals(T o) {
        return false;
    }
}

record B<T>(int a, List<T> t) {
    public boolean equals(T o) {
        return false;
    }
}

record C<T>(T a, int... t) {
    public boolean equals(T o) {
        return false;
    }
}

record D<T>(int a, java.util.List<T> t) {
    public D(int a, java.util.List<T> t) {
        this.a = a;
        this.t = t;
    }

    public boolean equals(T o) {
        return false;
    }
}

record E<T>(int a, @Deprecated T t) {
    E {
    }

    public boolean equals(T o) {
        return false;
    }
}

final record F<T extends Comparable<T>>(T t) {
    public boolean equals(T o) {
        return false;
    }
}

record H<T>(T t, java.lang.Object o) {
    public boolean equals(T o) {
        return false;
    }
}

record Z<T>() {
    public boolean equals(T o) {
        return false;
    }
}
