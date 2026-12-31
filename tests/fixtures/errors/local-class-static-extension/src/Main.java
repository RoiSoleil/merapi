class Main {
    static void m() {
        class Local {
            static {
                class Sub extends Local {
                }
            }
        }
        Local l = new Local();
    }
}
