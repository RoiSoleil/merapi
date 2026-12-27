abstract class A extends Record { }

class B extends java.lang.Record {
    public int hashCode() { return 1; }
    public boolean equals(Object o) { return true; }
    public String toString() { return ""; }
}

class Main {
    Object o = new Record() {
        public int hashCode() { return 1; }
        public boolean equals(Object o) { return true; }
        public String toString() { return ""; }
    };

    void m() { abstract class L extends Record { } }

    record R(int x) { }
}
