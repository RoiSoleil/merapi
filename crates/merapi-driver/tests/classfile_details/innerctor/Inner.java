package innerctor;

class Inner {
    int f;
    class Base {
        Base(int x) {
        }
    }
    class Sub extends Base {
        int g = 3;
        Sub(int x,
            int y)
        {
            super(x);
            g = f;
        }
        Sub()
        {
            this(1,
                2);
        }
        Sub(String s)
        {
            super(4);
        }
        Sub(long l)
        {
            super(4);
            System.out.println(
                f);
        }
    }
    class Impl {
        Impl()
        {
            f++;
        }
    }
    Object m(int a, String b) {
        class Loc extends Base {
            Loc()
            {
                super(1);
                System.out.println(a + b);
            }
        }
        return new Loc();
    }
}
