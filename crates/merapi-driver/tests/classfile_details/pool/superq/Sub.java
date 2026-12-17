package pool.superq;

public class Sub extends pool.superp.Base {
    class OnlyStaticConst {
        int a() {
            return Sub.super.SK;
        }
    }

    class OnlyInstConst {
        String a() {
            return Sub.super.fc;
        }
    }

    class Inner {
        int a() {
            return Sub.super.SK + 1;
        }

        String b() {
            return Sub.super.fc;
        }
    }

    int ownStatic() {
        return Sub.super.SK;
    }

    String ownInst() {
        return Sub.super.fc;
    }

    int ownSuper() {
        return super.SK;
    }

    String ownSuperInst() {
        return super.fc;
    }
}
