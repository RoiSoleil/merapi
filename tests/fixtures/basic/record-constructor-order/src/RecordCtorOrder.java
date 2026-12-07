record RecordCtorOrder(int x, String s) {
    static int count;

    void before() {
    }

    RecordCtorOrder() {
        this(0, "");
    }

    int after() {
        return x;
    }

    RecordCtorOrder(String s) {
        this(1, s);
    }

    record Compact(int y) {
        void m() {
        }

        Compact {
        }

        Compact(String s) {
            this(s.length());
        }
    }

    record Plain(long z) {
        void only() {
        }
    }

    public static void main(String[] args) {
        System.out.println(new RecordCtorOrder("a") + " " + new RecordCtorOrder() + " " + new Compact("ab") + " "
                + new Plain(3));
    }
}
