import java.util.*; import java.util.function.*; import java.lang.annotation.*;
class H01 {  void m(List<? extends int[]> l, List<? extends int[]> q) throws Exception { List.of(new StringBuilder("ab"),new StringBuffer("c")).forEach(x->System.out.println(x.length())); } }
