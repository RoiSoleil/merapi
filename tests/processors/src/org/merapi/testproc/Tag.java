package org.merapi.testproc;

import java.lang.annotation.ElementType;
import java.lang.annotation.Inherited;
import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.annotation.Target;

@Inherited
@Retention(RetentionPolicy.CLASS)
@Target({ElementType.TYPE, ElementType.PACKAGE, ElementType.FIELD, ElementType.METHOD,
        ElementType.CONSTRUCTOR, ElementType.PARAMETER, ElementType.TYPE_PARAMETER,
        ElementType.LOCAL_VARIABLE, ElementType.RECORD_COMPONENT})
public @interface Tag {
}
