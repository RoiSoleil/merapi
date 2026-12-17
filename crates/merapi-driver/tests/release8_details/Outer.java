package release8;

class Outer {
    private static final int SECRET = 5;
    private final int hidden = 6;
    private static int shared = 7;
    private int visible = 8;
    static final int PUBLIC = 9;

    class Inner {
        int a() {
            return SECRET;
        }

        int b() {
            return Outer.this.hidden;
        }

        int c() {
            return Outer.this.SECRET;
        }

        int d() {
            return shared;
        }

        int e() {
            return Outer.this.visible;
        }

        int f() {
            return Outer.this.PUBLIC;
        }
    }
}
