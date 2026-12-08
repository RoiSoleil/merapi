class E {
    static class Base {
        int x;
        static int s;
    }

    interface Parent {
        boolean check = true;
    }

    static class Sub extends Base implements Parent {
        int z;
        int w = 2;

        Sub(int v) {
            z = super.x;
            super.x = v;
            Sub.this.z = v;
            int a = Sub.super.s;
            boolean b = Parent.super.hashCode() > 0;
            super();
        }

        Sub(long v) {
            boolean c = Sub.super.check;
            this.z = 1;
            Sub.this.w = 2;
            super();
        }

        Sub() {
            Object o = new Sub(1) {
                int r = z + w;
            };
            super();
        }
    }
}
