import java.util.List;

class First {
    @SuppressWarnings("unchecked")
    void quiet(List<? extends Number> nums) {
        List<Integer> ints = (List<Integer>) nums;
        Number n = nums.get(0);
    }

    void loud(List<? extends Number> nums, List<? super Integer> sink) {
        Integer i = nums.get(0);
        String s = sink.get(0);
    }
}

public class Caps {
    void other(List<?> any, List<? extends CharSequence> cs) {
        String s = any.get(0);
        StringBuilder b = cs.get(0);
    }
}
