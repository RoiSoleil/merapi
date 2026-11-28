class B {
    void use() {
        new Old().old();
        new Old().gone();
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
