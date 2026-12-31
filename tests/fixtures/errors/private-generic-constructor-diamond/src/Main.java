class Main<E> {
    private Main() {}
}

class Use {
    void make() {
        Main<String> value = new Main<>();
    }
}
