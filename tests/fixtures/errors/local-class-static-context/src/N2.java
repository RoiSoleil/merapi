class N2 {
    void m() {
        class Local {
            interface Foo {
                default void m() {
                    new Local() { };
                }
            }
        }
    }
}
