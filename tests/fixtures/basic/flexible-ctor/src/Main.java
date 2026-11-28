public class Main {
    static class Base {
        final int v;

        Base(int v) {
            this.v = v;
            show();
        }

        void show() {
            System.out.println("base " + v);
        }
    }

    static class Sub extends Base {
        final String name;
        int count;

        Sub(int v, String name) {
            if (v < 0) {
                throw new IllegalArgumentException("negative");
            }
            String n = name.trim();
            this.name = n;
            count = n.length();
            super(v * 2);
        }

        Sub(String s) {
            int parsed = Integer.parseInt(s);
            this(parsed, "p" + parsed);
        }

        @Override
        void show() {
            System.out.println("sub " + name + " " + count);
        }
    }

    class Inner extends Base {
        final Object tag;

        Inner(Object tag) {
            this.tag = tag == null ? "none" : tag;
            super(tag == null ? 0 : tag.hashCode() % 10);
        }

        @Override
        void show() {
            System.out.println("inner " + tag);
        }
    }

    public static void main(String[] args) {
        Sub s = new Sub("21");
        System.out.println(s.v + " " + s.name + " " + s.count);
        new Main().new Inner(null);
        try {
            new Sub(-1, "x");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
