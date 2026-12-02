import java.util.List;

class P2 {
    void m(List l) {
        l.add("x");
        new Old().old();
    }
}

class Old {
    @Deprecated
    void old() {
    }

    @Deprecated(forRemoval = true)
    void gone() {
    }
}
