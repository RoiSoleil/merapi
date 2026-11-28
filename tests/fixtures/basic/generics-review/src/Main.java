import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

class Words<T extends Object & Iterable<String>> {
    final T source;

    Words(T source) {
        this.source = source;
    }

    int count() {
        int n = 0;
        for (String s : source) {
            n += s.length();
        }
        return n;
    }
}

class StringList extends ArrayList<String> {
}

public class Main {
    @SafeVarargs
    static <T> int count(T... items) {
        return items.length;
    }

    public static void main(String[] args) {
        StringList list = new StringList();
        list.add("ab");
        list.add("cde");
        System.out.println(new Words<StringList>(list).count());
        Object o = list;
        @SuppressWarnings("unchecked")
        List<String> typed = (List<String>) o;
        System.out.println(typed.size());
        List<String> one = new ArrayList<String>();
        List<List<String>> lists = Arrays.<List<String>>asList(one, one);
        System.out.println(lists.size());
        System.out.println(Main.<List<String>>count(one, one, one));
    }
}
