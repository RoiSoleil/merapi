import java.util.List;

class N {
    List raw;

    void m(List l) {
        l.add("x");
        new Old().old();
        new Old().gone();
        int a = undefined1;
        int b = undefined2;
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
