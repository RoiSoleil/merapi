package pool.boxedlam;

import java.util.function.Supplier;

public class Sub extends Base {
    static int bump() {
        return 3;
    }

    class Inner {
        Supplier<Integer> post() {
            Sub.super.pbi = 1;
            return () -> Sub.super.pbi++;
        }

        Supplier<Integer> pre() {
            Sub.super.pbi = 10;
            return () -> ++Sub.super.pbi;
        }

        Supplier<Long> lpost() {
            Sub.super.pl = 100L;
            return () -> Sub.super.pl--;
        }

        Supplier<Long> lpre() {
            Sub.super.pl = 100L;
            return () -> --Sub.super.pl;
        }

        Supplier<Integer> ipost() {
            Sub.super.pi = 6;
            return () -> Sub.super.pi++;
        }

        Supplier<Integer> ipre() {
            Sub.super.pi = 60;
            return () -> ++Sub.super.pi;
        }

        Supplier<Integer> compound() {
            Sub.super.pbi = 2;
            return () -> Sub.super.pbi += bump();
        }

        Supplier<Integer> capture(int k) {
            Sub.super.pbi = 20;
            return () -> Sub.super.pbi++ + k;
        }

        Supplier<Supplier<Integer>> nested() {
            Sub.super.pbi = 30;
            return () -> () -> Sub.super.pbi++;
        }
    }

    public static void main(String[] args) {
        Inner in = new Sub().new Inner();
        System.out.println(in.post().get() + " " + in.pre().get() + " " + in.lpost().get() + " "
                + in.lpre().get() + " " + in.ipost().get() + " " + in.ipre().get());
        System.out.println(in.compound().get() + " " + in.capture(4).get());
        System.out.println(in.nested().get().get());
        System.out.println(pool.boxedlam.Base.pbi + " " + pool.boxedlam.Base.pl + " " + in.ipre().get());
    }
}
