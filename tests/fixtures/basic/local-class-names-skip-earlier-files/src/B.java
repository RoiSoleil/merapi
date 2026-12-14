class Outer {
    Object o = new Object() {};

    Object m() {
        class Local {
        }
        Runnable r = new Runnable() {
            public void run() {
            }
        };
        return new Local();
    }

    public static void main(String[] args) {
        Outer outer = new Outer();
        System.out.println(outer.o.getClass().getName());
        System.out.println(outer.m().getClass().getName());
        System.out.println(new Outer$1().getClass().getName());
    }
}
