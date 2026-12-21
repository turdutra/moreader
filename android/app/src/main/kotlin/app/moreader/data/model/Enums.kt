package app.moreader.data.model

import kotlinx.serialization.KSerializer
import kotlinx.serialization.Serializable
import kotlinx.serialization.descriptors.PrimitiveKind
import kotlinx.serialization.descriptors.PrimitiveSerialDescriptor
import kotlinx.serialization.descriptors.SerialDescriptor
import kotlinx.serialization.encoding.Decoder
import kotlinx.serialization.encoding.Encoder

/** An enum whose JSON form is a string. */
interface WireValue {
    val wire: String
}

/**
 * Reads a string enum and maps a value this app does not know to [fallback], so a newer server
 * (ADR 0012 adds comic formats) never breaks decoding of a whole page of works.
 */
open class WireEnumSerializer<E>(
    serialName: String,
    private val entries: List<E>,
    private val fallback: E,
) : KSerializer<E> where E : Enum<E>, E : WireValue {
    override val descriptor: SerialDescriptor = PrimitiveSerialDescriptor(serialName, PrimitiveKind.STRING)

    override fun deserialize(decoder: Decoder): E {
        val raw = decoder.decodeString()
        return entries.firstOrNull { it.wire == raw } ?: fallback
    }

    override fun serialize(
        encoder: Encoder,
        value: E,
    ) = encoder.encodeString(value.wire)
}

@Serializable(with = ItemKindSerializer::class)
enum class ItemKind(
    override val wire: String,
) : WireValue {
    Epub("epub"),
    Pdf("pdf"),
    Audio("audio"),
    Comic("comic"),
    Mobi("mobi"),
    Fb2("fb2"),
    Unknown("unknown"),
}

object ItemKindSerializer : WireEnumSerializer<ItemKind>("ItemKind", ItemKind.entries, ItemKind.Unknown)

@Serializable(with = ContributorRoleSerializer::class)
enum class ContributorRole(
    override val wire: String,
) : WireValue {
    Author("author"),
    Narrator("narrator"),
    Translator("translator"),
    Unknown("unknown"),
}

object ContributorRoleSerializer :
    WireEnumSerializer<ContributorRole>("ContributorRole", ContributorRole.entries, ContributorRole.Unknown)

@Serializable(with = ReadStatusSerializer::class)
enum class ReadStatus(
    override val wire: String,
) : WireValue {
    Want("want"),
    Reading("reading"),
    Finished("finished"),
    Abandoned("abandoned"),
    Unknown("unknown"),
}

object ReadStatusSerializer : WireEnumSerializer<ReadStatus>("ReadStatus", ReadStatus.entries, ReadStatus.Unknown)

@Serializable(with = RoleSerializer::class)
enum class Role(
    override val wire: String,
) : WireValue {
    Admin("admin"),
    User("user"),
    Unknown("unknown"),
}

object RoleSerializer : WireEnumSerializer<Role>("Role", Role.entries, Role.Unknown)

/** How a comic is read (`ReadingDirection` of the API). */
@Serializable(with = ReadingDirectionSerializer::class)
enum class ReadingDirection(
    override val wire: String,
) : WireValue {
    Ltr("ltr"),
    Rtl("rtl"),
    Webtoon("webtoon"),
    Unknown("unknown"),
}

object ReadingDirectionSerializer :
    WireEnumSerializer<ReadingDirection>("ReadingDirection", ReadingDirection.entries, ReadingDirection.Unknown)

/** What a read was done with (`ReadFormat` of the API). */
@Serializable(with = ReadFormatSerializer::class)
enum class ReadFormat(
    override val wire: String,
) : WireValue {
    Ebook("ebook"),
    Audiobook("audiobook"),
    Unknown("unknown"),
}

object ReadFormatSerializer : WireEnumSerializer<ReadFormat>("ReadFormat", ReadFormat.entries, ReadFormat.Unknown)

@Serializable(with = ClippingKindSerializer::class)
enum class ClippingKind(
    override val wire: String,
) : WireValue {
    Quote("quote"),
    Region("region"),
    Page("page"),
    Moment("moment"),
    Unknown("unknown"),
}

object ClippingKindSerializer : WireEnumSerializer<ClippingKind>("ClippingKind", ClippingKind.entries, ClippingKind.Unknown)
