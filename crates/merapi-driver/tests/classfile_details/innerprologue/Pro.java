package innerprologue;

class Pro {
    int f;
    class Base {
        Base(int x) {
        }
    }
    class Sub extends Base {
        int g = 3;
        Sub(int x)
        {
            int y = x + 1;
            if (y > 3) {
                y++;
            }
            super(y);
            g = f;
        }
    }
}
