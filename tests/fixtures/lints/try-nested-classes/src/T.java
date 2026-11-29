import java.io.StringReader;

class T {
    static void use(Object o) {
    }

    void anonymous() throws Exception {
        try (final StringReader r = new StringReader("y")) {
            new Thread() {
                public void run() {
                    use(r);
                }
            }.start();
        }
    }

    void local() throws Exception {
        try (StringReader r = new StringReader("y")) {
            class L {
                void x() {
                    use(r);
                }
            }
        }
    }

    void lambdaInAnonymous() throws Exception {
        try (StringReader r = new StringReader("y")) {
            new Thread() {
                public void run() {
                    Runnable q = () -> use(r);
                }
            };
        }
    }

    void anonymousInAnonymous() throws Exception {
        try (StringReader r = new StringReader("y")) {
            new Thread() {
                public void run() {
                    new Object() {
                        Object field = r;
                    };
                }
            };
        }
    }

    void localInLambda() throws Exception {
        try (StringReader r = new StringReader("y")) {
            Runnable q = () -> {
                class M {
                    Object get() {
                        return r;
                    }
                }
            };
        }
    }

    void anonymousField() throws Exception {
        try (StringReader r = new StringReader("y")) {
            new Object() {
                Object g = r;
            };
        }
    }

    void laterResource() throws Exception {
        try (StringReader r = new StringReader("y");
                AutoCloseable c = new AutoCloseable() {
                    public void close() {
                        use(r);
                    }
                }) {
            c.hashCode();
        }
    }

    void explicitClose(int k) throws Exception {
        try (StringReader r = new StringReader("y")) {
            Runnable q = () -> r.close();
            switch (k) {
                case 1:
                    r.close();
                    break;
                default:
            }
            new Thread() {
                public void run() {
                    r.close();
                }
            };
        }
    }

    void unreferenced() throws Exception {
        try (StringReader r = new StringReader("y")) {
            new Thread() {
                public void run() {
                    use("other");
                }
            }.start();
        }
        try (StringReader s = new StringReader("z")) {
            class N {
                void x() {
                }
            }
        }
    }
}
