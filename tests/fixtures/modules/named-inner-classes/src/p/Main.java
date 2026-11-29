package p;

import java.util.Arrays;

public class Main {
    public static void main(String[] args) {
        Arrays.stream(Outer.class.getDeclaredClasses())
                .map(Class::getName)
                .sorted()
                .forEach(System.out::println);
        System.out.println(Outer.Factory.class.getDeclaringClass().getName());
        System.out.println(Outer.State.class.isMemberClass());
    }
}
