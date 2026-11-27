package app;

import util.MathUtil;
import util.*;
import static util.MathUtil.square;
import static java.lang.Math.*;
import java.util.Arrays;

public class Main {
    public static void main(String[] args) {
        System.out.println(MathUtil.cube(3));
        System.out.println(square(4));
        System.out.println(new Counter().incr().incr().value());
        System.out.println(max(3, 9) + abs(-2));
        System.out.println(PI > 3);
        int[] a = {3, 1, 2};
        Arrays.sort(a);
        System.out.println(Arrays.toString(a));
        System.out.println(Helper.help());
    }
}

class Helper {
    static String help() { return "helped"; }
}
