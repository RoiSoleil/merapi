class DeadErr {
    static void m(Object o) {
    }

    static void run(boolean x) {
        if (false) {
            int s = "not an int";
            m(s);
            DeadErr.d = 1;
        }
        if (x) {
            m(new Object() {
                void q() {
                    int u = o;
                }
            });
        }
    }

    static int d;
}